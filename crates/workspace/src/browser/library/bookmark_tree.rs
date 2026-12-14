//! Bookmarks as a tree: bar entries are bookmarks or folders; a folder holds bookmarks (one level).

use serde::{Deserialize, Serialize};

use super::{Library, write_list};

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
pub(crate) struct Bookmark {
    pub url: String,
    pub title: String,
    /// Bookmarks inside a folder. Empty for a plain bookmark and in old saved files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Bookmark>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
}

impl Bookmark {
    pub(crate) fn page(url: &str, title: &str) -> Self {
        Self { url: url.to_string(), title: title.to_string(), children: Vec::new(), folder: false }
    }

    pub(crate) fn new_folder(name: &str) -> Self {
        Self { url: String::new(), title: name.to_string(), children: Vec::new(), folder: true }
    }
}

/// Where an entry is: its place on the bar, and its place inside that folder when it is in one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct EntryPath {
    pub top: usize,
    pub child: Option<usize>,
}

impl EntryPath {
    pub(crate) fn on_bar(top: usize) -> Self {
        Self { top, child: None }
    }
}

pub(super) fn flatten(entries: &[Bookmark]) -> Vec<Bookmark> {
    let mut flat = Vec::new();
    for entry in entries {
        if entry.folder {
            flat.extend(entry.children.iter().cloned());
        } else {
            flat.push(entry.clone());
        }
    }
    flat
}

fn entry_mut(entries: &mut [Bookmark], path: EntryPath) -> Option<&mut Bookmark> {
    let top = entries.get_mut(path.top)?;
    match path.child {
        Some(child) => top.children.get_mut(child),
        None => Some(top),
    }
}

fn take_entry(entries: &mut Vec<Bookmark>, path: EntryPath) -> Option<Bookmark> {
    match path.child {
        Some(child) => {
            let folder = entries.get_mut(path.top)?;
            (child < folder.children.len()).then(|| folder.children.remove(child))
        }
        None => (path.top < entries.len()).then(|| entries.remove(path.top)),
    }
}

fn remove_page(entries: &mut Vec<Bookmark>, url: &str) {
    entries.retain(|entry| entry.folder || entry.url != url);
    for folder in entries.iter_mut().filter(|entry| entry.folder) {
        folder.children.retain(|child| child.url != url);
    }
}

impl Library {
    pub(super) fn refresh_flat(&mut self) {
        self.bookmarks = flatten(&self.entries);
    }

    pub(super) fn save_bookmarks(&mut self) {
        self.refresh_flat();
        write_list("bookmarks.json", &self.entries);
    }

    pub(super) fn add_page(&mut self, url: &str, title: &str) {
        self.entries.push(Bookmark::page(url, title));
    }

    pub(super) fn remove_page(&mut self, url: &str) {
        remove_page(&mut self.entries, url);
    }

    pub(crate) fn rename_entry(&mut self, path: EntryPath, title: &str) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        if let Some(entry) = entry_mut(&mut self.entries, path) {
            entry.title = title.to_string();
            self.save_bookmarks();
        }
    }

    pub(crate) fn delete_entry(&mut self, path: EntryPath) {
        if take_entry(&mut self.entries, path).is_some() {
            self.save_bookmarks();
        }
    }

    pub(crate) fn add_folder(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() {
            self.entries.push(Bookmark::new_folder(name));
            self.save_bookmarks();
        }
    }

    pub(crate) fn entry(&self, path: EntryPath) -> Option<&Bookmark> {
        let top = self.entries.get(path.top)?;
        match path.child {
            Some(child) => top.children.get(child),
            None => Some(top),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(entries: &[Bookmark]) -> Vec<&str> {
        entries.iter().map(|entry| entry.title.as_str()).collect()
    }

    fn sample() -> Vec<Bookmark> {
        vec![Bookmark::page("https://a.com", "a"), Bookmark::new_folder("work"), Bookmark::page("https://b.com", "b")]
    }

    #[::core::prelude::v1::test]
    fn old_files_without_folder_fields_load() {
        let loaded: Vec<Bookmark> = serde_json::from_str(r#"[{"url":"https://a.com","title":"a"}]"#).unwrap();
        assert_eq!(loaded, vec![Bookmark::page("https://a.com", "a")]);
        assert!(!serde_json::to_string(&loaded).unwrap().contains("children"));
    }

    #[::core::prelude::v1::test]
    fn flatten_lists_folder_children_in_place() {
        let mut entries = sample();
        entries[1].children.push(Bookmark::page("https://c.com", "c"));
        assert_eq!(titles(&flatten(&entries)), vec!["a", "c", "b"]);
    }

    #[::core::prelude::v1::test]
    fn remove_page_finds_it_inside_folders() {
        let mut entries = sample();
        entries[1].children.push(Bookmark::page("https://c.com", "c"));
        remove_page(&mut entries, "https://c.com");
        assert!(entries[1].children.is_empty());
    }

    #[::core::prelude::v1::test]
    fn deleting_a_folder_takes_its_bookmarks() {
        let mut entries = sample();
        take_entry(&mut entries, EntryPath::on_bar(1));
        assert_eq!(titles(&entries), vec!["a", "b"]);
    }
}
