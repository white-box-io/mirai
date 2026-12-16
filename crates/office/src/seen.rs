//! Upload safety net: the server md5 of each file as Mirai last saw it (after a check, pull or upload),
//! in `~/.mirai/server_seen.json`. An upload stops when the server copy changed since then,
//! so nobody's newer server edit gets overwritten.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use crate::Connection;

/// Parallel pulls and uploads update the file at the same time: one read or write of it at a time, so no
/// thread reads it half written or saves over another thread's hashes.
static SEEN_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    SEEN_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn seen_file() -> PathBuf {
    paths::mirai_dir().join("server_seen.json")
}

fn key(connection: &Connection, remote_path: &str) -> String {
    format!("{}@{}:{}", connection.user, connection.host, remote_path)
}

fn load() -> BTreeMap<String, String> {
    std::fs::read_to_string(seen_file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn remember(connection: &Connection, seen: &[(String, String)]) {
    if seen.is_empty() {
        return;
    }
    let _guard = lock();
    let mut hashes = load();
    for (remote_path, hash) in seen {
        hashes.insert(key(connection, remote_path), hash.clone());
    }
    let _ = std::fs::create_dir_all(paths::mirai_dir());
    if let Ok(text) = serde_json::to_string_pretty(&hashes) {
        let _ = std::fs::write(seen_file(), text);
    }
}

pub fn last_seen(connection: &Connection, remote_path: &str) -> Option<String> {
    let _guard = lock();
    load().get(&key(connection, remote_path)).cloned()
}

/// Why an upload over `server_now` must stop, or None when it is safe. `force`: the user chose Force upload
/// (the server copy is still backed up first).
pub fn upload_blocker(last_seen: Option<&String>, server_now: Option<&String>, local: Option<&String>, force: bool) -> Option<&'static str> {
    if force {
        return None;
    }
    match (server_now, last_seen) {
        (None, _) => None,
        (Some(now), _) if Some(now) == local => None,
        (Some(now), Some(seen)) if now == seen => None,
        (Some(_), Some(_)) => Some("SKIPPED: the server copy changed since your last pull. Diff it, or use Force upload."),
        (Some(_), None) => Some(NEVER_SEEN),
    }
}

pub const NEVER_SEEN: &str = "SKIPPED: Mirai never saw this server copy. Diff it, or use Force upload.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_stops_only_on_unseen_server_changes() {
        let (old, new, mine) = ("a".to_string(), "b".to_string(), "c".to_string());
        assert_eq!(upload_blocker(Some(&old), Some(&old), Some(&mine), false), None);
        assert_eq!(upload_blocker(None, None, Some(&mine), false), None);
        assert_eq!(upload_blocker(None, Some(&mine), Some(&mine), false), None);
        assert!(upload_blocker(Some(&old), Some(&new), Some(&mine), false).is_some());
        assert!(upload_blocker(None, Some(&new), Some(&mine), false).is_some());
        assert_eq!(upload_blocker(None, Some(&new), Some(&mine), true), None);
        assert_eq!(upload_blocker(Some(&old), Some(&new), Some(&mine), true), None, "force skips every check");
    }
}
