//! One open brain per project for the whole Mirai process. The mirai-brain MCP server (every provider),
//! the live feed from agents' reads and edits, and the Brain tab all share it, so a project is scanned
//! once and every agent sees what the others just learned.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use crate::Brain;

/// A brain older than this is brought up to date (a stat of every file, ~0.1 s for 1,500 files) before it answers.
pub const FRESH_MILLIS: i64 = 15_000;

static OPEN: LazyLock<Mutex<HashMap<String, Arc<Mutex<Brain>>>>> = LazyLock::new(Default::default);

fn key(root: &Path) -> String {
    root.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The project's brain, opened on first use and kept up to date. Blocking: the first call on a project
/// scans it (a few seconds for a big one), so call it off async and UI threads.
pub fn shared(root: &Path) -> Result<Arc<Mutex<Brain>>, String> {
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }
    let brain = {
        let mut open = OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match open.get(&key(root)) {
            Some(brain) => brain.clone(),
            None => {
                let brain = Arc::new(Mutex::new(Brain::open(root).map_err(|error| format!("could not open the brain of {}: {error}", root.display()))?));
                open.insert(key(root), brain.clone());
                brain
            }
        }
    };
    {
        let mut guard = brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let stale = guard.refreshed_at().is_none_or(|at| crate::store::now_millis() - at > FRESH_MILLIS);
        if stale {
            guard.refresh().map_err(|error| format!("could not read {}: {error}", root.display()))?;
        }
    }
    Ok(brain)
}

/// The folders of every brain open in this Mirai, for work that goes over all of them (the card writer).
pub fn open_roots() -> Vec<std::path::PathBuf> {
    let open: Vec<Arc<Mutex<Brain>>> = OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).values().cloned().collect();
    open.iter().map(|brain| brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).root().to_path_buf()).collect()
}

/// Closes a project's brain (its window or project closed); the next use opens it again.
pub fn forget(root: &Path) {
    OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&key(root));
}
