//! Task chains on disk (`~/.mirai/chains.json`), so steps that have not started survive a restart.
//! After a restart every chain waits for the user's Continue or Drop.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::chains::Chain;

pub fn load(path: &Path) -> Vec<Chain> {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save(path: &Path, chains: &[Chain]) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(chains).map_err(std::io::Error::other)?;
    paths::safe_file::atomic_write(path, &bytes)
}

/// Writes on a background thread; a newer list is never overwritten by an older one.
pub fn save_in_background(chains: Vec<Chain>) {
    static NEXT_SNAPSHOT: AtomicU64 = AtomicU64::new(1);
    static LAST_WRITTEN: Mutex<u64> = Mutex::new(0);
    let snapshot = NEXT_SNAPSHOT.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut last_written = LAST_WRITTEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if snapshot > *last_written {
            let _ = save(&default_path(), &chains);
            *last_written = snapshot;
        }
    });
}

#[cfg(not(test))]
pub fn default_path() -> PathBuf {
    paths::mirai_dir().join("chains.json")
}

/// Tests never touch the user's own file.
#[cfg(test)]
pub fn default_path() -> PathBuf {
    std::env::temp_dir().join(format!("mirai-hub-tests-{}", std::process::id())).join("chains.json")
}

pub fn after_restart(mut chains: Vec<Chain>) -> Vec<Chain> {
    chains.retain(|chain| !chain.waiting.is_empty());
    for chain in &mut chains {
        chain.paused_by_restart = true;
    }
    chains
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn test_dir() -> PathBuf {
        std::env::temp_dir().join(format!("mirai-chains-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()))
    }

    fn chain(waiting: bool) -> Chain {
        Chain {
            id: "chain-1".into(),
            cwd: "C:/project".into(),
            current_thread: "thread-1".into(),
            waiting: if waiting { VecDeque::from([crate::chains::ChainStep { agent_id: "agent".into(), prompt: "next".into(), template: None, owns: vec![] }]) } else { VecDeque::new() },
            parent_thread_id: None,
            paused_by_restart: false,
        }
    }

    #[test]
    fn saves_and_loads_round_trip() {
        let dir = test_dir();
        let path = dir.join("chains.json");
        assert!(save(&path, &[chain(true)]).is_ok());
        let loaded = load(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].waiting[0].prompt, "next");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_json_loads_empty() {
        let dir = test_dir();
        let path = dir.join("chains.json");
        std::fs::create_dir_all(&dir).expect("create test directory");
        std::fs::write(&path, "{bad json").expect("write invalid JSON");
        assert!(load(&path).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_file_loads_empty() {
        assert!(load(&test_dir().join("none.json")).is_empty());
    }

    #[test]
    fn restart_drops_empty_and_pauses_waiting() {
        let chains = after_restart(vec![chain(false), chain(true)]);
        assert_eq!(chains.len(), 1);
        assert!(chains[0].paused_by_restart);
    }

    #[test]
    fn tests_never_use_the_users_file() {
        assert!(default_path().starts_with(std::env::temp_dir()));
    }
}
