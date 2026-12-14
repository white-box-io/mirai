//! Saved designs and your own templates, as JSON in `~/.mirai/qr_studio/`. Uploaded pictures are copied into `assets/`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::document::Document;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Design,
    Template,
}

impl Kind {
    fn folder(self) -> &'static str {
        match self {
            Kind::Design => "designs",
            Kind::Template => "templates",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedItem {
    pub id: String,
    pub name: String,
    pub page_label: String,
    pub modified_secs: u64,
}

#[derive(Serialize, Deserialize)]
struct SavedFile {
    name: String,
    modified_secs: u64,
    document: Document,
}

pub struct Store {
    root: PathBuf,
}

fn now_millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or(0)
}

fn slug(name: &str) -> String {
    let text: String = name.chars().map(|character| if character.is_ascii_alphanumeric() { character.to_ascii_lowercase() } else { '-' }).collect();
    let text = text.trim_matches('-').to_string();
    if text.is_empty() { "design".into() } else { text.chars().take(40).collect() }
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn standard() -> Self {
        Self::new(paths::mirai_dir().join("qr_studio"))
    }

    fn file_path(&self, kind: Kind, id: &str) -> PathBuf {
        self.root.join(kind.folder()).join(format!("{id}.json"))
    }

    pub fn list(&self, kind: Kind) -> Vec<SavedItem> {
        let Ok(entries) = std::fs::read_dir(self.root.join(kind.folder())) else { return Vec::new() };
        let mut items: Vec<SavedItem> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let id = path.file_stem()?.to_str()?.to_string();
                let saved: SavedFile = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
                Some(SavedItem { id, name: saved.name, page_label: saved.document.page.label(), modified_secs: saved.modified_secs })
            })
            .collect();
        items.sort_by_key(|item| std::cmp::Reverse(item.modified_secs));
        items
    }

    /// Saves under `existing_id` when given (an overwrite), else under a new id. Returns the id.
    pub fn save(&self, kind: Kind, name: &str, document: &Document, existing_id: Option<&str>) -> Result<String, String> {
        let id = existing_id.map(str::to_string).unwrap_or_else(|| format!("{}-{}", slug(name), now_millis()));
        let saved = SavedFile { name: name.trim().to_string(), modified_secs: (now_millis() / 1000) as u64, document: document.clone() };
        let path = self.file_path(kind, &id);
        std::fs::create_dir_all(path.parent().ok_or("no folder")?).map_err(|error| error.to_string())?;
        std::fs::write(&path, serde_json::to_string_pretty(&saved).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
        Ok(id)
    }

    pub fn load(&self, kind: Kind, id: &str) -> Option<(String, Document)> {
        let saved: SavedFile = serde_json::from_str(&std::fs::read_to_string(self.file_path(kind, id)).ok()?).ok()?;
        Some((saved.name, saved.document))
    }

    pub fn delete(&self, kind: Kind, id: &str) {
        let _ = std::fs::remove_file(self.file_path(kind, id));
    }

    /// Copies an uploaded picture into the assets folder so a saved design keeps working. Returns the new path.
    pub fn import_asset(&self, source: &Path) -> Result<String, String> {
        let name = source.file_name().and_then(|name| name.to_str()).ok_or("bad file name")?;
        let folder = self.root.join("assets");
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let target = folder.join(format!("{}-{name}", now_millis()));
        std::fs::copy(source, &target).map_err(|error| error.to_string())?;
        Ok(target.to_string_lossy().replace('\\', "/"))
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
pub fn ago_label(now_secs: u64, then_secs: u64) -> String {
    let seconds = now_secs.saturating_sub(then_secs);
    match seconds {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86399 => format!("{} h ago", seconds / 3600),
        _ => format!("{} days ago", seconds / 86400),
    }
}

pub fn now_secs() -> u64 {
    (now_millis() / 1000) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_list_load_delete_round_trip() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().to_path_buf());
        let document = Document::starter();
        let id = store.save(Kind::Design, "My Poster!", &document, None).unwrap();
        assert!(id.starts_with("my-poster-"));
        let items = store.list(Kind::Design);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "My Poster!");
        assert_eq!(items[0].page_label, "210 × 297 mm");
        assert_eq!(store.load(Kind::Design, &id).unwrap().1, document);
        assert!(store.list(Kind::Template).is_empty());
        store.delete(Kind::Design, &id);
        assert!(store.list(Kind::Design).is_empty());
    }

    #[test]
    fn assets_are_copied() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("logo.png");
        std::fs::write(&source, b"png").unwrap();
        let store = Store::new(folder.path().join("studio"));
        let copied = store.import_asset(&source).unwrap();
        assert!(Path::new(&copied).exists());
        assert!(copied.contains("assets"));
    }

    #[test]
    fn ago_labels() {
        assert_eq!(ago_label(100, 100), "just now");
        assert_eq!(ago_label(1000, 400), "10 min ago");
        assert_eq!(ago_label(20000, 0), "5 h ago");
        assert_eq!(ago_label(200000, 0), "2 days ago");
    }
}
