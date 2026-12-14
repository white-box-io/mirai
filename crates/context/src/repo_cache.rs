//! Repo map cache on disk: `~/.mirai/projects/<key>/repo_map.json`.

use crate::symbols::Symbol;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub modified_millis: u64,
    pub size: u64,
    pub symbols: Vec<Symbol>,
}

pub type FileEntries = BTreeMap<String, FileEntry>;

/// Folder name plus a hash of the full path, so two projects with the same folder name never share a cache.
pub fn project_key(root: &Path) -> String {
    let name = root.file_name().and_then(|name| name.to_str()).unwrap_or("project");
    let safe_name: String = name.chars().map(|character| if character.is_alphanumeric() { character } else { '_' }).collect();
    format!("{safe_name}-{:016x}", fnv_hash(&root.to_string_lossy().to_lowercase()))
}

fn fnv_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3))
}

pub fn cache_file(root: &Path) -> PathBuf {
    paths::mirai_dir().join("projects").join(project_key(root)).join("repo_map.json")
}

pub fn load(cache_path: &Path) -> FileEntries {
    let Ok(text) = std::fs::read_to_string(cache_path) else { return FileEntries::new() };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save(cache_path: &Path, entries: &FileEntries) {
    let Some(folder) = cache_path.parent() else { return };
    if std::fs::create_dir_all(folder).is_err() {
        return;
    }
    if let Ok(text) = serde_json::to_string(entries) {
        let _ = std::fs::write(cache_path, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbols::SymbolKind;

    #[test]
    fn key_differs_for_same_folder_name() {
        let first = project_key(Path::new("C:/a/site"));
        let second = project_key(Path::new("C:/b/site"));
        assert_ne!(first, second);
        assert!(first.starts_with("site-"));
    }

    #[test]
    fn save_then_load_round_trips() {
        let folder = tempfile::tempdir().unwrap();
        let cache_path = folder.path().join("deep").join("repo_map.json");
        let mut entries = FileEntries::new();
        let symbol = Symbol { kind: SymbolKind::Function, name: "go".into(), args: "".into(), line: 4, end_line: 4 };
        entries.insert("a.php".into(), FileEntry { modified_millis: 5, size: 9, symbols: vec![symbol] });
        save(&cache_path, &entries);
        assert_eq!(load(&cache_path), entries);
    }

    #[test]
    fn missing_or_broken_cache_loads_empty() {
        let folder = tempfile::tempdir().unwrap();
        assert!(load(&folder.path().join("none.json")).is_empty());
        let broken = folder.path().join("broken.json");
        std::fs::write(&broken, "not json").unwrap();
        assert!(load(&broken).is_empty());
    }
}
