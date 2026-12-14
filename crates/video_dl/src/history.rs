//! Recent downloads, kept in `~/.mirai/video_downloads.json` (newest first).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub title: String,
    pub url: String,
    pub path: String,
    pub when: String,
}

fn history_file() -> PathBuf {
    paths::mirai_dir().join("video_downloads.json")
}

fn load_from(file: &Path) -> Vec<HistoryEntry> {
    std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn add_to(file: &Path, entry: HistoryEntry) -> Vec<HistoryEntry> {
    let mut entries = load_from(file);
    entries.insert(0, entry);
    entries.truncate(MAX_ENTRIES);
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let _ = std::fs::write(file, serde_json::to_string_pretty(&entries).unwrap_or_default());
    entries
}

pub fn load() -> Vec<HistoryEntry> {
    load_from(&history_file())
}

pub fn add(entry: HistoryEntry) -> Vec<HistoryEntry> {
    add_to(&history_file(), entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str) -> HistoryEntry {
        HistoryEntry { title: title.into(), url: "u".into(), path: "p".into(), when: "now".into() }
    }

    #[::core::prelude::v1::test]
    fn newest_entry_goes_first_and_survives_reload() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("video_downloads.json");
        add_to(&file, entry("first"));
        add_to(&file, entry("second"));
        let loaded = load_from(&file);
        assert_eq!(loaded.iter().map(|item| item.title.as_str()).collect::<Vec<_>>(), ["second", "first"]);
    }
}
