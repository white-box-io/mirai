//! Polling fallback for WSL folders. Windows can't watch `\\wsl.localhost\...` for changes, so a
//! background thread compares a file snapshot every few seconds and raises a flag. The UI thread only
//! reads that flag: walking a WSL tree goes over the 9P bridge and must never run on the UI thread.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

pub const WSL_POLL_INTERVAL: Duration = Duration::from_secs(3);
/// Build output, package folders and `.git`: large, and their changes never need a tree reload.
pub const SKIPPED_FOLDERS: [&str; 9] = ["target", "node_modules", ".git", "vendor", "dist", "build", ".next", ".venv", "__pycache__"];

type Snapshot = BTreeMap<PathBuf, (u64, Option<SystemTime>, bool)>;

pub struct WslPoll {
    changed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl WslPoll {
    pub fn new(root: PathBuf) -> Self {
        let changed = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_changed, thread_stop) = (changed.clone(), stop.clone());
        let spawned = std::thread::Builder::new().name("wsl-poll".into()).spawn(move || {
            let mut previous = scan(&root);
            while !thread_stop.load(Ordering::Relaxed) {
                std::thread::sleep(WSL_POLL_INTERVAL);
                if thread_stop.load(Ordering::Relaxed) {
                    break;
                }
                let started = Instant::now();
                let snapshot = scan(&root);
                if snapshot != previous {
                    thread_changed.store(true, Ordering::Relaxed);
                    previous = snapshot;
                }
                // A big tree on a slow bridge: wait longer so polling never takes more than a fifth of the time.
                std::thread::sleep(started.elapsed().saturating_mul(4).saturating_sub(WSL_POLL_INTERVAL));
            }
        });
        if spawned.is_err() {
            // No thread: fall back to a reload every interval, which take_changed reports below.
            changed.store(true, Ordering::Relaxed);
        }
        Self { changed, stop }
    }

    /// True once after the thread saw a change. Cheap: reads a flag only.
    pub fn take_changed(&mut self, _now: Instant) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

impl Drop for WslPoll {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn scan(root: &Path) -> Snapshot {
    let mut snapshot = BTreeMap::new();
    walk(root, &mut snapshot);
    snapshot
}

fn walk(folder: &Path, snapshot: &mut Snapshot) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else { continue };
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if file_type.is_dir() && SKIPPED_FOLDERS.contains(&name.as_ref()) {
            continue;
        }
        let path = entry.path();
        let metadata = entry.metadata().ok();
        let len = metadata.as_ref().map_or(0, |metadata| metadata.len());
        // A folder's own time can settle late on Windows; its entries already show adds and removes.
        let modified = if file_type.is_dir() { None } else { metadata.as_ref().and_then(|metadata| metadata.modified().ok()) };
        snapshot.insert(path.clone(), (len, modified, file_type.is_dir()));
        if file_type.is_dir() {
            walk(&path, snapshot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_build_folders_and_git() {
        let root = std::env::temp_dir().join(format!("mirai-wsl-poll-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        for skipped in SKIPPED_FOLDERS {
            fs::create_dir_all(root.join(skipped)).unwrap();
            fs::write(root.join(skipped).join("file"), "a").unwrap();
        }
        fs::write(root.join("src").join("main.rs"), "a").unwrap();
        let first = scan(&root);
        assert_eq!(first, scan(&root));
        for skipped in SKIPPED_FOLDERS {
            fs::write(root.join(skipped).join("file"), "longer").unwrap();
        }
        assert_eq!(first, scan(&root));
        fs::write(root.join("src").join("main.rs"), "changed").unwrap();
        assert_ne!(first, scan(&root));
        let _ = fs::remove_dir_all(&root);
    }
}
