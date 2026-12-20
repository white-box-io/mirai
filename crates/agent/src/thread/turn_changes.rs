//! What the current (or just ended) turn changed: each edited file with its +/− line counts, for the team room's
//! "Changed N files" row. Counts are the thread's diff of that file.

use super::*;

impl Thread {
    /// (path as the agent wrote it, added, removed) for every file this turn edited, in edit order.
    pub fn turn_changes(&self) -> Vec<(String, usize, usize)> {
        self.turn_edited
            .iter()
            .map(|edited| match self.changes.iter().find(|change| normalize_path(&change.path) == *edited) {
                Some(change) => (change.path.clone(), change.added, change.removed),
                None => (edited.clone(), 0, 0),
            })
            .collect()
    }

    /// True when this turn's edits named the file (any spelling of the path).
    pub fn edited_this_turn(&self, path: &str) -> bool {
        let wanted = normalize_path(path);
        self.turn_edited.iter().any(|edited| edited.eq_ignore_ascii_case(&wanted))
    }
}
