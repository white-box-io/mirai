//! Last known quota per account, kept in `~/.mirai/quota_cache.json`, so sleeping accounts still show
//! what was left when Mirai last heard from them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::quota::Quota;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CachedQuota {
    pub quota: Quota,
    /// Unix seconds when this quota was last received.
    pub seen_at: u64,
}

type CacheMap = BTreeMap<String, CachedQuota>;

static MEMORY: Mutex<Option<CacheMap>> = Mutex::new(None);

fn cache_path() -> PathBuf {
    paths::mirai_dir().join("quota_cache.json")
}

fn read_file(path: &Path) -> CacheMap {
    let Ok(text) = std::fs::read_to_string(path) else { return CacheMap::new() };
    serde_json::from_str(&text).unwrap_or_default()
}

fn write_file(path: &Path, entries: &CacheMap) -> std::io::Result<()> {
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_string_pretty(entries)?)?;
    std::fs::rename(&temporary, path)
}

/// Remembers a fresh quota for the account, in memory and on disk.
pub fn remember(account_id: &str, quota: &Quota) {
    let mut memory = MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let entries = memory.get_or_insert_with(|| read_file(&cache_path()));
    entries.insert(account_id.to_string(), CachedQuota { quota: quota.clone(), seen_at: quota.checked_at });
    let _ = write_file(&cache_path(), entries);
}

/// The last quota Mirai saw for the account, if any.
pub fn recall(account_id: &str) -> Option<CachedQuota> {
    let mut memory = MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    memory.get_or_insert_with(|| read_file(&cache_path())).get(account_id).cloned()
}

/// True when the window's reset time has passed, so its percentage is out of date.
pub fn reset_has_passed(resets_at: Option<u64>, now: u64) -> bool {
    resets_at.is_some_and(|at| at <= now)
}

/// "just now", "5m ago", "3h ago", "2d ago".
pub fn ago(seen_at: u64, now: u64) -> String {
    let seconds = now.saturating_sub(seen_at);
    match seconds {
        0..60 => "just now".into(),
        60..3_600 => format!("{}m ago", seconds / 60),
        3_600..86_400 => format!("{}h ago", seconds / 3_600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::QuotaWindow;

    fn sample() -> Quota {
        Quota { primary: Some(QuotaWindow { used_percent: 30.0, window_minutes: Some(300), resets_at: Some(2000), credits_used: None, credits_limit: None }), secondary: None, plan: Some("plus".into()), reached: false, checked_at: 1000 }
    }

    #[::core::prelude::v1::test]
    fn writes_and_reads_back() {
        let path = std::env::temp_dir().join(format!("mirai-quota-cache-{}.json", std::process::id()));
        let mut entries = CacheMap::new();
        entries.insert("codex-1".into(), CachedQuota { quota: sample(), seen_at: 1000 });
        write_file(&path, &entries).unwrap();
        assert_eq!(read_file(&path), entries);
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_file(&path);
    }

    #[::core::prelude::v1::test]
    fn missing_or_broken_file_is_empty() {
        let missing = std::env::temp_dir().join("mirai-quota-cache-missing.json");
        assert!(read_file(&missing).is_empty());
    }

    #[::core::prelude::v1::test]
    fn past_reset_is_stale() {
        assert!(reset_has_passed(Some(100), 100));
        assert!(reset_has_passed(Some(99), 100));
        assert!(!reset_has_passed(Some(101), 100));
        assert!(!reset_has_passed(None, 100));
    }

    #[::core::prelude::v1::test]
    fn ago_words() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5m ago");
        assert_eq!(ago(0, 7_300), "2h ago");
        assert_eq!(ago(0, 200_000), "2d ago");
    }
}
