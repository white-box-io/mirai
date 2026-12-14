//! Brings imported bookmarks into the library: folders merge by name, known addresses are skipped.

use std::collections::HashSet;

use super::Library;
use super::bookmark_chrome::parse_chrome_json;
use super::bookmark_html::{export_netscape, parse_netscape};
use super::bookmark_tree::{Bookmark, flatten};

fn merge_entries(existing: &mut Vec<Bookmark>, imported: Vec<Bookmark>) -> usize {
    let mut seen: HashSet<String> = flatten(existing).into_iter().map(|page| page.url).collect();
    let mut added = 0;
    for entry in imported {
        if !entry.folder {
            if seen.insert(entry.url.clone()) {
                existing.push(entry);
                added += 1;
            }
            continue;
        }
        let index = match existing.iter().position(|known| known.folder && known.title == entry.title) {
            Some(index) => index,
            None => {
                existing.push(Bookmark::new_folder(&entry.title));
                existing.len() - 1
            }
        };
        for child in entry.children {
            if seen.insert(child.url.clone()) {
                existing[index].children.push(child);
                added += 1;
            }
        }
    }
    added
}

impl Library {
    pub(crate) fn export_bookmarks_html(&self) -> String {
        export_netscape(&self.entries)
    }

    /// Merges bookmark HTML or a Chrome/Edge JSON file (not saved yet). Returns how many bookmarks were new.
    pub(crate) fn import_bookmarks_text(&mut self, text: &str) -> Result<usize, String> {
        let imported = if text.trim_start().starts_with('{') { parse_chrome_json(text)? } else { parse_netscape(text) };
        Ok(merge_entries(&mut self.entries, imported))
    }

    pub(crate) fn persist_bookmarks(&mut self) {
        self.save_bookmarks();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(name: &str, urls: &[&str]) -> Bookmark {
        let mut folder = Bookmark::new_folder(name);
        folder.children = urls.iter().map(|url| Bookmark::page(url, url)).collect();
        folder
    }

    #[::core::prelude::v1::test]
    fn merge_joins_folders_and_skips_known_urls() {
        let mut existing = vec![Bookmark::page("https://a.com", "a"), folder_with("Dev", &["https://d.com"])];
        let imported = vec![Bookmark::page("https://a.com", "again"), Bookmark::page("https://n.com", "n"), folder_with("Dev", &["https://d.com", "https://e.com"]), folder_with("New", &["https://a.com", "https://f.com"])];
        assert_eq!(merge_entries(&mut existing, imported), 3);
        assert_eq!(existing.len(), 4);
        assert_eq!(existing[1].children.len(), 2);
        assert_eq!(existing[3].children, vec![Bookmark::page("https://f.com", "https://f.com")]);
    }

    #[::core::prelude::v1::test]
    fn export_import_round_trip_through_the_library() {
        let mut source = Library::default();
        source.entries = vec![Bookmark::page("https://a.com", "a"), folder_with("Dev", &["https://d.com"])];
        let html = source.export_bookmarks_html();
        let mut target = Library::default();
        assert_eq!(target.import_bookmarks_text(&html), Ok(2));
        assert_eq!(target.entries, source.entries);
        assert_eq!(target.import_bookmarks_text(&html), Ok(0));
    }
}
