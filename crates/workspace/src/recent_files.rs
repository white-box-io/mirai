//! Most recently used files, newest first: feeds Ctrl+P's empty list and Ctrl+Tab. Kept in memory
//! and saved (top 20) in `~/.mirai/recent_files.json`. Each project only sees the files under its folder.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const MAX_RECENT: usize = 20;
/// Presses of Ctrl+Tab closer than this walk one frozen list instead of re-sorting it.
const CYCLE_WINDOW: Duration = Duration::from_millis(1500);

static RECENT_FILES: LazyLock<Mutex<Vec<PathBuf>>> = LazyLock::new(|| Mutex::new(load()));
static CYCLE: Mutex<Option<Cycle>> = Mutex::new(None);

struct Cycle {
    last_press: Instant,
    files: Vec<PathBuf>,
    position: usize,
}

fn recent_file() -> PathBuf {
    paths::mirai_dir().join("recent_files.json")
}

fn load() -> Vec<PathBuf> {
    let saved: Vec<String> = paths::safe_file::read_or_quarantine(&recent_file(), |text| serde_json::from_str(text).ok()).unwrap_or_default();
    saved.into_iter().map(PathBuf::from).take(MAX_RECENT).collect()
}

fn save(recent: &[PathBuf]) {
    let names: Vec<String> = recent.iter().map(|path| path.to_string_lossy().into_owned()).collect();
    let Ok(text) = serde_json::to_string(&names) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&recent_file(), text.as_bytes()) {
        eprintln!("could not save recent files: {error}");
    }
}

pub(crate) fn remember(path: &Path) {
    let Ok(mut recent) = RECENT_FILES.lock() else { return };
    if recent.first().is_some_and(|newest| newest == path) {
        return;
    }
    recent.retain(|known| known != path);
    recent.insert(0, path.to_path_buf());
    recent.truncate(MAX_RECENT);
    save(&recent);
}

/// Existing files under `root`, newest first.
pub(crate) fn recent_under(root: &Path) -> Vec<PathBuf> {
    let recent = RECENT_FILES.lock().map(|recent| recent.clone()).unwrap_or_default();
    recent.into_iter().filter(|path| path.starts_with(root) && path.is_file()).collect()
}

/// The next file for Ctrl+Tab: `open_files` ordered newest-used first, then walked one step per press.
pub(crate) fn next_in_cycle(open_files: &[PathBuf]) -> Option<PathBuf> {
    let mut cycle = CYCLE.lock().ok()?;
    let continuing = cycle.as_ref().is_some_and(|cycle| cycle.last_press.elapsed() < CYCLE_WINDOW);
    if !continuing {
        *cycle = Some(Cycle { last_press: Instant::now(), files: most_recent_first(open_files), position: 0 });
    }
    let cycle = cycle.as_mut()?;
    if cycle.files.len() < 2 {
        return None;
    }
    cycle.position = (cycle.position + 1) % cycle.files.len();
    cycle.last_press = Instant::now();
    cycle.files.get(cycle.position).cloned()
}

fn most_recent_first(open_files: &[PathBuf]) -> Vec<PathBuf> {
    let recent = RECENT_FILES.lock().map(|recent| recent.clone()).unwrap_or_default();
    let mut ordered: Vec<PathBuf> = recent.into_iter().filter(|path| open_files.contains(path)).collect();
    for path in open_files {
        if !ordered.contains(path) {
            ordered.push(path.clone());
        }
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_files_never_used_come_after_recent_ones() {
        let open = vec![PathBuf::from("zz-never-used-a"), PathBuf::from("zz-never-used-b")];
        assert_eq!(most_recent_first(&open), open);
    }
}
