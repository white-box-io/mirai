//! Remembers the last text sent per thread and file, so a re-attached file can go out as a small diff.

use similar::TextDiff;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const DEFAULT_MAX_BYTES: usize = 8 * 1024 * 1024;
const DIFF_CONTEXT_LINES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    Full(String),
    Diff(String),
    Unchanged,
}

struct Stored {
    hash: u64,
    text: String,
    stamp: u64,
}

pub struct DeltaTracker {
    stored: HashMap<(String, String), Stored>,
    total_bytes: usize,
    max_bytes: usize,
    clock: u64,
}

impl Default for DeltaTracker {
    fn default() -> Self {
        DeltaTracker::with_limit(DEFAULT_MAX_BYTES)
    }
}

impl DeltaTracker {
    pub fn with_limit(max_bytes: usize) -> DeltaTracker {
        DeltaTracker { stored: HashMap::new(), total_bytes: 0, max_bytes, clock: 0 }
    }

    /// Decides what to send for this file now, and remembers it as the new last-sent text.
    pub fn prepare(&mut self, thread: &str, path: &str, new_text: &str) -> Sent {
        let key = (thread.to_string(), path.to_string());
        let new_hash = hash_text(new_text);
        let sent = match self.stored.get(&key) {
            None => Sent::Full(new_text.to_string()),
            Some(old) if old.hash == new_hash && old.text == new_text => Sent::Unchanged,
            Some(old) => choose_diff_or_full(&old.text, new_text),
        };
        self.remember(key, new_hash, new_text);
        sent
    }

    pub fn forget_thread(&mut self, thread: &str) {
        let keys: Vec<(String, String)> = self.stored.keys().filter(|(stored_thread, _)| stored_thread == thread).cloned().collect();
        for key in keys {
            self.remove(&key);
        }
    }

    pub fn stored_bytes(&self) -> usize {
        self.total_bytes
    }

    fn remember(&mut self, key: (String, String), hash: u64, text: &str) {
        self.remove(&key);
        if text.len() > self.max_bytes {
            return;
        }
        self.clock += 1;
        self.total_bytes += text.len();
        self.stored.insert(key, Stored { hash, text: text.to_string(), stamp: self.clock });
        self.evict_oldest_until_within_limit();
    }

    fn remove(&mut self, key: &(String, String)) {
        if let Some(old) = self.stored.remove(key) {
            self.total_bytes -= old.text.len();
        }
    }

    fn evict_oldest_until_within_limit(&mut self) {
        while self.total_bytes > self.max_bytes {
            let Some(oldest) = self.stored.iter().min_by_key(|(_, stored)| stored.stamp).map(|(key, _)| key.clone()) else { return };
            self.remove(&oldest);
        }
    }
}

fn hash_text(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn choose_diff_or_full(old_text: &str, new_text: &str) -> Sent {
    let diff = TextDiff::from_lines(old_text, new_text)
        .unified_diff()
        .context_radius(DIFF_CONTEXT_LINES)
        .header("previous", "current")
        .to_string();
    if diff.len() * 2 < new_text.len() { Sent::Diff(diff) } else { Sent::Full(new_text.to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long_file(changed_line: &str) -> String {
        let mut lines: Vec<String> = (0..200).map(|number| format!("line number {number} of the file")).collect();
        lines[100] = changed_line.to_string();
        lines.join("\n") + "\n"
    }

    #[test]
    fn first_time_is_full() {
        let mut tracker = DeltaTracker::default();
        assert_eq!(tracker.prepare("t1", "a.php", "hello\n"), Sent::Full("hello\n".into()));
    }

    #[test]
    fn same_text_is_unchanged() {
        let mut tracker = DeltaTracker::default();
        tracker.prepare("t1", "a.php", "hello\n");
        assert_eq!(tracker.prepare("t1", "a.php", "hello\n"), Sent::Unchanged);
    }

    #[test]
    fn small_edit_in_big_file_is_a_diff() {
        let mut tracker = DeltaTracker::default();
        tracker.prepare("t1", "a.php", &long_file("old"));
        let Sent::Diff(diff) = tracker.prepare("t1", "a.php", &long_file("new")) else { panic!("expected a diff") };
        assert!(diff.contains("-old"));
        assert!(diff.contains("+new"));
        assert!(diff.len() < long_file("new").len() / 2);
    }

    #[test]
    fn big_rewrite_is_full() {
        let mut tracker = DeltaTracker::default();
        tracker.prepare("t1", "a.php", &long_file("old"));
        let rewritten = "completely different\ncontent\n".repeat(20);
        assert_eq!(tracker.prepare("t1", "a.php", &rewritten), Sent::Full(rewritten));
    }

    #[test]
    fn small_file_edit_is_full_because_diff_is_not_smaller() {
        let mut tracker = DeltaTracker::default();
        tracker.prepare("t1", "a.php", "one\ntwo\n");
        assert_eq!(tracker.prepare("t1", "a.php", "one\nthree\n"), Sent::Full("one\nthree\n".into()));
    }

    #[test]
    fn threads_and_paths_are_tracked_separately() {
        let mut tracker = DeltaTracker::default();
        tracker.prepare("t1", "a.php", "hello\n");
        assert_eq!(tracker.prepare("t2", "a.php", "hello\n"), Sent::Full("hello\n".into()));
        assert_eq!(tracker.prepare("t1", "b.php", "hello\n"), Sent::Full("hello\n".into()));
    }

    #[test]
    fn diff_is_computed_against_the_last_sent_text() {
        let mut tracker = DeltaTracker::default();
        tracker.prepare("t1", "a.php", &long_file("one"));
        tracker.prepare("t1", "a.php", &long_file("two"));
        let Sent::Diff(diff) = tracker.prepare("t1", "a.php", &long_file("three")) else { panic!("expected a diff") };
        assert!(diff.contains("-two"));
    }

    #[test]
    fn size_cap_evicts_the_oldest_file() {
        let mut tracker = DeltaTracker::with_limit(25);
        tracker.prepare("t1", "a.php", "0123456789\n");
        tracker.prepare("t1", "b.php", "0123456789\n");
        tracker.prepare("t1", "c.php", "0123456789\n");
        assert!(tracker.stored_bytes() <= 25);
        assert_eq!(tracker.prepare("t1", "a.php", "0123456789\n"), Sent::Full("0123456789\n".into()));
    }

    #[test]
    fn forget_thread_drops_its_files() {
        let mut tracker = DeltaTracker::default();
        tracker.prepare("t1", "a.php", "hello\n");
        tracker.forget_thread("t1");
        assert_eq!(tracker.stored_bytes(), 0);
        assert_eq!(tracker.prepare("t1", "a.php", "hello\n"), Sent::Full("hello\n".into()));
    }
}
