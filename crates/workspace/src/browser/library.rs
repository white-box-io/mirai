//! Bookmarks and history, saved as JSON in `~/.mirai/browser/`. History feeds the address bar suggestions.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

mod bookmark_chrome;
mod bookmark_html;
mod bookmark_merge;
mod bookmark_tree;
mod history_saver;
mod html_tokens;

pub(crate) use bookmark_chrome::{CHROME_NAME, EDGE_NAME, browser_bookmarks_file, browser_has_bookmarks};
pub(crate) use bookmark_tree::{Bookmark, EntryPath};
use history_saver::HistorySaver;

const MAX_HISTORY: usize = 3000;
/// History may grow this far past the cap before the oldest entries are dropped, so pruning is rare.
const PRUNE_SLACK: usize = 200;
const MAX_SUGGESTIONS: usize = 8;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub(crate) struct Visit {
    pub url: String,
    pub title: String,
    pub visits: u32,
    /// Seconds since 1970, for "most recent first".
    pub last_seen: u64,
}

#[derive(Default)]
pub(crate) struct Library {
    /// The bookmarks bar: bookmarks and folders, in order. This is what `bookmarks.json` holds.
    pub entries: Vec<Bookmark>,
    /// Every real bookmark, folders opened up, for menus and suggestions.
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<Visit>,
    /// Position of each url in `history`.
    history_index: HashMap<String, usize>,
    history_saver: Option<HistorySaver>,
}

fn folder() -> PathBuf {
    paths::mirai_dir().join("browser")
}

fn read_list<T: for<'a> Deserialize<'a>>(name: &str) -> Vec<T> {
    std::fs::read_to_string(folder().join(name)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Writes to a temporary file first, so a crash never leaves a half-written list.
fn write_atomic(name: &str, text: &str) {
    let _ = std::fs::create_dir_all(folder());
    let target = folder().join(name);
    let temporary = folder().join(format!("{name}.tmp"));
    if std::fs::write(&temporary, text).is_ok() && std::fs::rename(&temporary, &target).is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
}

fn write_list<T: Serialize>(name: &str, list: &[T]) {
    if let Ok(text) = serde_json::to_string_pretty(list) {
        write_atomic(name, &text);
    }
}

fn index_history(history: &[Visit]) -> HashMap<String, usize> {
    history.iter().enumerate().map(|(position, visit)| (visit.url.clone(), position)).collect()
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or_default()
}

/// Pages not worth remembering: blank pages and Mirai's own error pages.
fn is_worth_saving(url: &str) -> bool {
    !url.is_empty() && !url.starts_with("about:") && !url.starts_with("data:")
}

/// A suggestion row: title, url, and whether it is a bookmark.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Suggestion {
    pub title: String,
    pub url: String,
    pub bookmarked: bool,
}

impl Library {
    pub(crate) fn load() -> Self {
        let history: Vec<Visit> = read_list("history.json");
        let history_index = index_history(&history);
        let mut library = Self { entries: read_list("bookmarks.json"), history, history_index, ..Self::default() };
        library.refresh_flat();
        library
    }

    pub(crate) fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|bookmark| bookmark.url == url)
    }

    /// Adds the page, or removes it when it is already bookmarked. Returns true when it is now bookmarked.
    pub(crate) fn toggle_bookmark(&mut self, url: &str, title: &str) -> bool {
        if !is_worth_saving(url) {
            return false;
        }
        let now_bookmarked = if self.is_bookmarked(url) {
            self.remove_page(url);
            false
        } else {
            let title = if title.trim().is_empty() { url.to_string() } else { title.trim().to_string() };
            self.add_page(url, &title);
            true
        };
        self.save_bookmarks();
        now_bookmarked
    }

    pub(crate) fn remember_visit(&mut self, url: &str, title: &str) {
        if !is_worth_saving(url) {
            return;
        }
        match self.history_index.get(url).and_then(|position| self.history.get_mut(*position)) {
            Some(visit) => {
                visit.visits += 1;
                visit.last_seen = now_seconds();
                if !title.trim().is_empty() {
                    visit.title = title.trim().to_string();
                }
            }
            None => {
                self.history_index.insert(url.to_string(), self.history.len());
                self.history.push(Visit { url: url.to_string(), title: title.trim().to_string(), visits: 1, last_seen: now_seconds() });
            }
        }
        self.prune_history();
        self.save_history_soon();
    }

    fn prune_history(&mut self) {
        if self.history.len() <= MAX_HISTORY + PRUNE_SLACK {
            return;
        }
        self.history.sort_by(|first, second| second.last_seen.cmp(&first.last_seen));
        self.history.truncate(MAX_HISTORY);
        self.history_index = index_history(&self.history);
    }

    fn save_history_soon(&mut self) {
        let saver = self.history_saver.get_or_insert_with(HistorySaver::start);
        saver.save_soon(&self.history);
    }

    /// The last known title of a page, from bookmarks or history.
    pub(crate) fn title_for(&self, url: &str) -> Option<String> {
        let from_bookmark = self.bookmarks.iter().find(|bookmark| bookmark.url == url).map(|bookmark| bookmark.title.clone());
        let from_history = || self.history_index.get(url).and_then(|position| self.history.get(*position)).map(|visit| visit.title.clone());
        from_bookmark.or_else(from_history).filter(|title| !title.trim().is_empty() && title != url)
    }

    /// Updates the title of a visit once the page knows it.
    pub(crate) fn set_title(&mut self, url: &str, title: &str) {
        if title.trim().is_empty() {
            return;
        }
        let Some(visit) = self.history_index.get(url).and_then(|position| self.history.get_mut(*position)) else { return };
        if visit.title != title.trim() {
            visit.title = title.trim().to_string();
            self.save_history_soon();
        }
    }

    /// Bookmarks first, then history by visits and recency, matching every word of `typed`.
    pub(crate) fn suggestions(&self, typed: &str) -> Vec<Suggestion> {
        let words: Vec<String> = typed.to_lowercase().split_whitespace().map(String::from).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let matches = |url: &str, title: &str| {
            let haystack = format!("{} {}", url.to_lowercase(), title.to_lowercase());
            words.iter().all(|word| haystack.contains(word.as_str()))
        };
        let mut found: Vec<Suggestion> = self.bookmarks.iter().filter(|bookmark| matches(&bookmark.url, &bookmark.title)).map(|bookmark| Suggestion { title: bookmark.title.clone(), url: bookmark.url.clone(), bookmarked: true }).collect();
        let mut visits: Vec<&Visit> = self.history.iter().filter(|visit| matches(&visit.url, &visit.title)).collect();
        visits.sort_by(|first, second| second.visits.cmp(&first.visits).then(second.last_seen.cmp(&first.last_seen)));
        for visit in visits {
            if found.len() >= MAX_SUGGESTIONS {
                break;
            }
            if !found.iter().any(|suggestion| suggestion.url == visit.url) {
                found.push(Suggestion { title: visit.title.clone(), url: visit.url.clone(), bookmarked: false });
            }
        }
        found.truncate(MAX_SUGGESTIONS);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        Library {
            bookmarks: vec![Bookmark::page("https://docs.rs/gpui", "gpui docs")],
            history: vec![
                Visit { url: "https://github.com/zed".into(), title: "Zed".into(), visits: 5, last_seen: 10 },
                Visit { url: "https://github.com/gpui".into(), title: "GPUI repo".into(), visits: 2, last_seen: 20 },
            ],
            ..Library::default()
        }
    }

    #[test]
    fn bookmarks_come_first_and_every_word_must_match() {
        let found = library().suggestions("gpui");
        assert_eq!(found[0].url, "https://docs.rs/gpui");
        assert!(found[0].bookmarked);
        assert_eq!(found.len(), 2);
        assert_eq!(library().suggestions("github zed").len(), 1);
        assert!(library().suggestions("  ").is_empty());
    }
}
