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

/// Where the bookmark of `url` is: on the bar or inside a folder.
fn find_page(entries: &[Bookmark], url: &str) -> Option<EntryPath> {
    for (top, entry) in entries.iter().enumerate() {
        if !entry.folder && entry.url == url {
            return Some(EntryPath::on_bar(top));
        }
        if let Some(child) = entry.children.iter().position(|child| child.url == url) {
            return Some(EntryPath { top, child: Some(child) });
        }
    }
    None
}

/// Moves a bookmark into the folder at `to_folder`, or onto the bar when it is None. Folders stay on the
/// bar (folders hold bookmarks only). Returns false when nothing moved.
fn move_entry(entries: &mut Vec<Bookmark>, from: EntryPath, to_folder: Option<usize>) -> bool {
    let Some(moving) = entries.get(from.top).and_then(|top| match from.child {
        Some(child) => top.children.get(child),
        None => Some(top),
    }) else {
        return false;
    };
    if moving.folder || (from.child.is_none() && to_folder.is_none()) || (from.child.is_some() && to_folder == Some(from.top)) {
        return false;
    }
    if let Some(target) = to_folder
        && !entries.get(target).is_some_and(|entry| entry.folder)
    {
        return false;
    }
    let Some(entry) = take_entry(entries, from) else { return false };
    match to_folder {
        // Taking a bar entry from before the folder moves the folder one place left.
        Some(target) => {
            let target = if from.child.is_none() && from.top < target { target - 1 } else { target };
            entries[target].children.push(entry);
        }
        None => entries.push(entry),
    }
    true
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
        if self.folder_named(name).is_some() {
            self.save_bookmarks();
        }
    }

    /// The bar place of the folder called `name` (any case), made when there is none. None for a blank name.
    fn folder_named(&mut self, name: &str) -> Option<usize> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        if let Some(top) = self.entries.iter().position(|entry| entry.folder && entry.title.eq_ignore_ascii_case(name)) {
            return Some(top);
        }
        self.entries.push(Bookmark::new_folder(name));
        Some(self.entries.len() - 1)
    }

    /// Where the bookmark of `url` is, when the page is bookmarked.
    pub(crate) fn page_path(&self, url: &str) -> Option<EntryPath> {
        find_page(&self.entries, url)
    }

    /// Moves a bookmark into a folder (`Some(bar place)`) or out onto the bar (`None`).
    pub(crate) fn move_entry(&mut self, from: EntryPath, to_folder: Option<usize>) {
        if move_entry(&mut self.entries, from, to_folder) {
            self.save_bookmarks();
        }
    }

    /// Makes a folder called `name` (or finds the one already there) and moves the bookmark into it.
    pub(crate) fn move_entry_to_new_folder(&mut self, from: EntryPath, name: &str) {
        let url = match self.entry(from) {
            Some(entry) if !entry.folder => entry.url.clone(),
            _ => return,
        };
        let Some(target) = self.folder_named(name) else { return };
        // The new folder went on the end of the bar, so `from` still points at the same bookmark.
        let from = find_page(&self.entries, &url).unwrap_or(from);
        move_entry(&mut self.entries, from, Some(target));
        self.save_bookmarks();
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
    fn a_bar_bookmark_moves_into_a_folder_after_it() {
        let mut entries = sample();
        assert!(move_entry(&mut entries, EntryPath::on_bar(0), Some(1)));
        assert_eq!(titles(&entries), vec!["work", "b"]);
        assert_eq!(titles(&entries[0].children), vec!["a"]);
    }

    #[::core::prelude::v1::test]
    fn a_bar_bookmark_moves_into_a_folder_before_it() {
        let mut entries = sample();
        assert!(move_entry(&mut entries, EntryPath::on_bar(2), Some(1)));
        assert_eq!(titles(&entries), vec!["a", "work"]);
        assert_eq!(titles(&entries[1].children), vec!["b"]);
    }

    #[::core::prelude::v1::test]
    fn a_folder_bookmark_moves_back_to_the_bar_and_between_folders() {
        let mut entries = sample();
        entries.push(Bookmark::new_folder("home"));
        entries[1].children.push(Bookmark::page("https://c.com", "c"));
        assert!(move_entry(&mut entries, EntryPath { top: 1, child: Some(0) }, Some(3)));
        assert!(entries[1].children.is_empty());
        assert_eq!(titles(&entries[3].children), vec!["c"]);
        assert!(move_entry(&mut entries, EntryPath { top: 3, child: Some(0) }, None));
        assert_eq!(titles(&entries), vec!["a", "work", "b", "home", "c"]);
    }

    #[::core::prelude::v1::test]
    fn moves_that_change_nothing_are_refused() {
        let mut entries = sample();
        entries[1].children.push(Bookmark::page("https://c.com", "c"));
        let before = entries.clone();
        assert!(!move_entry(&mut entries, EntryPath::on_bar(1), None), "a folder stays on the bar");
        assert!(!move_entry(&mut entries, EntryPath::on_bar(0), None), "already on the bar");
        assert!(!move_entry(&mut entries, EntryPath { top: 1, child: Some(0) }, Some(1)), "already in that folder");
        assert!(!move_entry(&mut entries, EntryPath::on_bar(0), Some(2)), "the target is not a folder");
        assert!(!move_entry(&mut entries, EntryPath::on_bar(9), Some(1)), "no such bookmark");
        assert_eq!(entries, before);
    }

    #[::core::prelude::v1::test]
    fn pages_are_found_on_the_bar_and_in_folders() {
        let mut entries = sample();
        entries[1].children.push(Bookmark::page("https://c.com", "c"));
        assert_eq!(find_page(&entries, "https://b.com"), Some(EntryPath::on_bar(2)));
        assert_eq!(find_page(&entries, "https://c.com"), Some(EntryPath { top: 1, child: Some(0) }));
        assert_eq!(find_page(&entries, "https://x.com"), None);
    }

    #[::core::prelude::v1::test]
    fn moving_into_a_new_folder_reuses_one_with_the_same_name() {
        let mut library = Library { entries: sample(), ..Library::default() };
        let from = EntryPath::on_bar(0);
        let url = library.entry(from).unwrap().url.clone();
        let target = library.folder_named("WORK").unwrap();
        let found = find_page(&library.entries, &url).unwrap();
        assert!(move_entry(&mut library.entries, found, Some(target)));
        assert_eq!(titles(&library.entries), vec!["work", "b"]);
        assert_eq!(library.folder_named("  "), None);
        assert_eq!(library.folder_named("reading"), Some(2));
    }

    #[::core::prelude::v1::test]
    fn deleting_a_folder_takes_its_bookmarks() {
        let mut entries = sample();
        take_entry(&mut entries, EntryPath::on_bar(1));
        assert_eq!(titles(&entries), vec!["a", "b"]);
    }
}
