//! One background thread writes `preferences.json`: saves coalesce for a short debounce, the latest wins,
//! and identical bytes are not written again. After a real write the caller's callback runs `settings.json` sync.

use super::Preferences;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(200);
const FLUSH_WAIT: Duration = Duration::from_secs(5);

pub(super) type AfterWrite = Arc<dyn Fn(&Preferences, u64) + Send + Sync>;

pub(super) enum Request {
    Save { preferences: Preferences, generation: u64 },
    Flush(Sender<()>),
}

pub(super) fn spawn(path: PathBuf, after_write: AfterWrite) -> Option<Sender<Request>> {
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("mirai-preferences-writer".into())
        .spawn(move || run(receiver, &path, &after_write))
        .ok()?;
    Some(sender)
}

/// Blocks until the writer has handled every earlier save and written the latest one.
pub(super) fn flush(sender: &Sender<Request>) {
    let (ack, done) = channel();
    if sender.send(Request::Flush(ack)).is_err() {
        return;
    }
    let _ = done.recv_timeout(FLUSH_WAIT);
}

/// Synchronous fallback for when the writer thread could not be started.
pub(super) fn write_now(path: &Path, preferences: &Preferences) {
    let mut last_written = None;
    write_preferences(path, preferences, &mut last_written);
}

fn run(receiver: Receiver<Request>, path: &Path, after_write: &AfterWrite) {
    let mut last_written = std::fs::read(path).ok();
    loop {
        let mut latest = match receiver.recv() {
            Ok(Request::Save { preferences, generation }) => (preferences, generation),
            Ok(Request::Flush(ack)) => {
                let _ = ack.send(());
                continue;
            }
            Err(_) => return,
        };
        let mut flushed = Vec::new();
        loop {
            match receiver.recv_timeout(DEBOUNCE) {
                Ok(Request::Save { preferences, generation }) => latest = (preferences, generation),
                Ok(Request::Flush(ack)) => {
                    flushed.push(ack);
                    break;
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        write_preferences(path, &latest.0, &mut last_written);
        after_write(&latest.0, latest.1);
        for ack in flushed {
            let _ = ack.send(());
        }
    }
}

fn write_preferences(path: &Path, preferences: &Preferences, last_written: &mut Option<Vec<u8>>) {
    let Ok(bytes) = serde_json::to_vec_pretty(preferences) else { return };
    if last_written.as_deref() == Some(bytes.as_slice()) && path.exists() {
        return;
    }
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    match paths::safe_file::atomic_write(path, &bytes) {
        Ok(()) => *last_written = Some(bytes),
        Err(error) => eprintln!("mirai: could not save preferences: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn scratch_path(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-prefs-writer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder.join("preferences.json")
    }

    fn preferences(size: f32) -> Preferences {
        Preferences { editor_font_size: size, ..Default::default() }
    }

    fn counted_spawn(path: PathBuf) -> (Sender<Request>, Arc<AtomicUsize>) {
        let writes = Arc::new(AtomicUsize::new(0));
        let counter = writes.clone();
        let sender = spawn(path, Arc::new(move |_, _| { counter.fetch_add(1, Ordering::SeqCst); })).unwrap();
        (sender, writes)
    }

    #[test]
    fn a_burst_of_saves_writes_only_the_last_value() {
        let path = scratch_path("coalesce");
        let (sender, writes) = counted_spawn(path.clone());
        for size in 1..=5 {
            sender.send(Request::Save { preferences: preferences(size as f32), generation: size }).unwrap();
        }
        flush(&sender);
        let written: Preferences = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written.editor_font_size, 5.);
        assert_eq!(writes.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn an_unchanged_value_is_not_written_again() {
        let path = scratch_path("unchanged");
        let (sender, _) = counted_spawn(path.clone());
        sender.send(Request::Save { preferences: preferences(7.), generation: 1 }).unwrap();
        flush(&sender);
        std::fs::write(&path, "sentinel").unwrap();
        sender.send(Request::Save { preferences: preferences(7.), generation: 2 }).unwrap();
        flush(&sender);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "sentinel");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
