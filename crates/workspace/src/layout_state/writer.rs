//! One background thread writes `layout.json`: saves coalesce for a short debounce, the latest state wins,
//! and identical bytes are not written again.

use super::LayoutState;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(200);
const FLUSH_WAIT: Duration = Duration::from_secs(5);

pub(super) enum Request {
    Save(LayoutState),
    Flush(Sender<()>),
}

pub(super) fn spawn(path: PathBuf) -> Option<Sender<Request>> {
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("mirai-layout-writer".into())
        .spawn(move || run(receiver, &path))
        .ok()?;
    Some(sender)
}

/// Blocks until the writer has handled every earlier save and written the latest state.
pub(super) fn flush(sender: &Sender<Request>) {
    let (ack, done) = channel();
    if sender.send(Request::Flush(ack)).is_err() {
        return;
    }
    let _ = done.recv_timeout(FLUSH_WAIT);
}

pub(super) fn write_state(path: &Path, state: &LayoutState) -> bool {
    let Some(bytes) = serialized(state) else { return false };
    write_bytes(path, &bytes)
}

fn serialized(state: &LayoutState) -> Option<Vec<u8>> {
    serde_json::to_vec_pretty(state).ok()
}

fn write_bytes(path: &Path, bytes: &[u8]) -> bool {
    match paths::safe_file::atomic_write(path, bytes) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("could not save {}: {error}", path.display());
            false
        }
    }
}

fn write_if_changed(path: &Path, state: &LayoutState, last_written: &mut Option<Vec<u8>>) {
    let Some(bytes) = serialized(state) else { return };
    if last_written.as_deref() == Some(bytes.as_slice()) && path.exists() {
        return;
    }
    if write_bytes(path, &bytes) {
        *last_written = Some(bytes);
    }
}

fn run(receiver: Receiver<Request>, path: &Path) {
    let mut last_written = std::fs::read(path).ok();
    loop {
        let mut latest = match receiver.recv() {
            Ok(Request::Save(state)) => state,
            Ok(Request::Flush(ack)) => {
                let _ = ack.send(());
                continue;
            }
            Err(_) => return,
        };
        let mut flushed = Vec::new();
        loop {
            match receiver.recv_timeout(DEBOUNCE) {
                Ok(Request::Save(state)) => latest = state,
                Ok(Request::Flush(ack)) => {
                    flushed.push(ack);
                    break;
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        write_if_changed(path, &latest, &mut last_written);
        for ack in flushed {
            let _ = ack.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_path(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-layout-writer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder.join("layout.json")
    }

    fn state(width: f32) -> LayoutState {
        LayoutState { sidebar_width: width, ..Default::default() }
    }

    fn read_state(path: &Path) -> LayoutState {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn a_burst_of_updates_writes_only_the_last_state() {
        let path = scratch_path("coalesce");
        let sender = spawn(path.clone()).unwrap();
        for width in 1..=5 {
            sender.send(Request::Save(state(width as f32))).unwrap();
        }
        flush(&sender);
        assert_eq!(read_state(&path).sidebar_width, 5.);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn an_unchanged_state_is_not_written_again() {
        let path = scratch_path("unchanged");
        let sender = spawn(path.clone()).unwrap();
        sender.send(Request::Save(state(7.))).unwrap();
        flush(&sender);
        std::fs::write(&path, "sentinel").unwrap();
        sender.send(Request::Save(state(7.))).unwrap();
        flush(&sender);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "sentinel");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn flush_waits_for_the_disk_write() {
        let path = scratch_path("flush");
        let sender = spawn(path.clone()).unwrap();
        sender.send(Request::Save(state(300.))).unwrap();
        flush(&sender);
        assert_eq!(read_state(&path).sidebar_width, 300.);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
