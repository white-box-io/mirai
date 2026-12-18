//! `threads.json`: every saved thread, written atomically with one `.bak` copy.

use anyhow::Result;
use std::path::PathBuf;

use crate::thread::SavedThread;

fn store_path() -> PathBuf {
    paths::threads_file()
}

fn read_threads_file(path: &std::path::Path) -> Option<Result<Vec<SavedThread>, ()>> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).map_err(|_| ()))
}

/// The threads in `path`. An unparsable file is moved aside and the `.bak` copy is tried instead.
pub(super) fn load_threads_file(path: &std::path::Path) -> Vec<SavedThread> {
    match read_threads_file(path) {
        Some(Ok(threads)) => threads,
        None => Vec::new(),
        Some(Err(())) => {
            super::prefs_store::quarantine_corrupt_file(path);
            read_threads_file(&path.with_extension("json.bak")).and_then(Result::ok).unwrap_or_default()
        }
    }
}

pub(super) fn is_valid_json_list(path: &std::path::Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| serde_json::from_slice::<Vec<serde::de::IgnoredAny>>(&bytes).is_ok())
}

pub fn load() -> Vec<SavedThread> {
    let path = store_path();
    let mut threads = load_threads_file(&path);
    let file_time = std::fs::metadata(&path).and_then(|meta| meta.modified()).ok().map(crate::thread::unix_seconds).unwrap_or(0);
    for thread in threads.iter_mut().filter(|thread| thread.last_active_unix == 0) {
        thread.last_active_unix = file_time;
    }
    threads
}

pub fn save(threads: &[SavedThread]) -> Result<()> {
    write_threads(threads)
}

/// Same file as `save`, from shared copies so the caller need not clone them.
pub fn save_shared(threads: &[std::sync::Arc<SavedThread>]) -> Result<()> {
    write_threads(threads)
}

fn write_threads<T: serde::Serialize + ?Sized>(threads: &T) -> Result<()> {
    let path = store_path();
    // Keep the last non-empty list, so a bad run can never erase every thread for good.
    // A file that is not a valid list never replaces the backup.
    let previous_has_content = std::fs::metadata(&path).is_ok_and(|meta| meta.len() > 2);
    if previous_has_content && is_valid_json_list(&path) {
        let _ = std::fs::copy(&path, path.with_extension("json.bak"));
    }
    paths::safe_file::atomic_write(&path, &serde_json::to_vec_pretty(threads)?)?;
    Ok(())
}
