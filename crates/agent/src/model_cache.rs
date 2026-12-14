//! The model and effort lists each account showed last time, so the picker is filled before a session opens.
//! Kept in memory and in `~/.mirai/model_cache.json`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct CachedModels {
    pub models: Vec<(String, String)>,
    pub model_notes: Vec<(String, String)>,
    pub efforts: Vec<String>,
}

type Entries = HashMap<String, CachedModels>;

fn memory() -> &'static Mutex<Option<Entries>> {
    static MEMORY: OnceLock<Mutex<Option<Entries>>> = OnceLock::new();
    MEMORY.get_or_init(|| Mutex::new(None))
}

fn cache_file() -> PathBuf {
    paths::mirai_dir().join("model_cache.json")
}

/// A missing or corrupt file is an empty cache.
fn read_entries(path: &Path) -> Entries {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_entries(path: &Path, entries: &Entries) -> std::io::Result<()> {
    let text = serde_json::to_string(entries).map_err(std::io::Error::other)?;
    let temporary = path.with_file_name("model_cache.json.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

/// Stores `agent_id`'s lists. True when they differ from what was stored.
fn store_entry(entries: &mut Entries, agent_id: &str, lists: CachedModels) -> bool {
    if entries.get(agent_id) == Some(&lists) {
        return false;
    }
    entries.insert(agent_id.to_string(), lists);
    true
}

/// The lists of the last session this account opened.
pub fn lookup(agent_id: &str) -> Option<CachedModels> {
    let mut guard = memory().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let entries = guard.get_or_insert_with(|| read_entries(&cache_file()));
    entries.get(agent_id).cloned()
}

/// Remembers the lists of an opened session. Empty model lists are ignored.
pub fn remember(agent_id: &str, models: &[(String, String)], model_notes: &[(String, String)], efforts: &[String]) {
    if models.is_empty() {
        return;
    }
    let lists = CachedModels { models: models.to_vec(), model_notes: model_notes.to_vec(), efforts: efforts.to_vec() };
    let mut guard = memory().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let entries = guard.get_or_insert_with(|| read_entries(&cache_file()));
    if store_entry(entries, agent_id, lists) {
        let _ = write_entries(&cache_file(), entries);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists(model: &str) -> CachedModels {
        CachedModels { models: vec![(model.into(), model.into())], model_notes: Vec::new(), efforts: vec!["low".into()] }
    }

    #[test]
    fn store_entry_reports_changes_only() {
        let mut entries = Entries::new();
        assert!(store_entry(&mut entries, "a", lists("m1")));
        assert!(!store_entry(&mut entries, "a", lists("m1")));
        assert!(store_entry(&mut entries, "a", lists("m2")));
        assert!(store_entry(&mut entries, "b", lists("m1")));
    }

    #[test]
    fn missing_or_corrupt_file_is_empty() {
        let folder = std::env::temp_dir().join(format!("mirai-model-cache-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("model_cache.json");
        assert!(read_entries(&path).is_empty());
        std::fs::write(&path, "{ not json").unwrap();
        assert!(read_entries(&path).is_empty());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn written_entries_read_back() {
        let folder = std::env::temp_dir().join(format!("mirai-model-cache-rw-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("model_cache.json");
        let mut entries = Entries::new();
        store_entry(&mut entries, "a", lists("m1"));
        write_entries(&path, &entries).unwrap();
        assert_eq!(read_entries(&path), entries);
        assert!(!folder.join("model_cache.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
