//! Go Back and Go Forward (Alt+Left / Alt+Right) through earlier cursor positions.

use super::*;

const MAX_BACK_ENTRIES: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavEntry {
    pub path: PathBuf,
    pub offset: usize,
}

#[derive(Default)]
pub struct NavHistory {
    back: Vec<NavEntry>,
    forward: Vec<NavEntry>,
}

impl NavHistory {
    pub fn record(&mut self, entry: NavEntry) {
        if self.back.last() == Some(&entry) {
            return;
        }
        self.forward.clear();
        self.push_back(entry);
    }

    pub fn go_back(&mut self, current: NavEntry) -> Option<NavEntry> {
        let previous = self.back.pop()?;
        self.forward.push(current);
        Some(previous)
    }

    pub fn go_forward(&mut self, current: NavEntry) -> Option<NavEntry> {
        let next = self.forward.pop()?;
        self.push_back(current);
        Some(next)
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    fn push_back(&mut self, entry: NavEntry) {
        self.back.push(entry);
        if self.back.len() > MAX_BACK_ENTRIES {
            self.back.remove(0);
        }
    }
}

impl EditorPane {
    pub fn can_go_back(&self) -> bool {
        self.nav_history.can_go_back()
    }

    pub fn can_go_forward(&self) -> bool {
        self.nav_history.can_go_forward()
    }

    pub fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.current_nav_entry(cx) else { return };
        let Some(entry) = self.nav_history.go_back(current) else { return };
        self.open_nav_entry(entry, window, cx);
    }

    pub fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.current_nav_entry(cx) else { return };
        let Some(entry) = self.nav_history.go_forward(current) else { return };
        self.open_nav_entry(entry, window, cx);
    }

    /// Records the shown file and cursor, unless the pane is itself moving through history.
    pub(super) fn record_nav_position(&mut self, cx: &App) {
        if self.navigating {
            return;
        }
        if let Some(entry) = self.current_nav_entry(cx) {
            self.nav_history.record(entry);
        }
    }

    fn current_nav_entry(&self, cx: &App) -> Option<NavEntry> {
        let file = self.files.get(self.active)?;
        let offset = file.editor.read(cx).cursor();
        Some(NavEntry { path: file.path.clone(), offset })
    }

    fn open_nav_entry(&mut self, entry: NavEntry, window: &mut Window, cx: &mut Context<Self>) {
        self.navigating = true;
        self.open_at(entry.path, None, window, cx);
        self.place_nav_offset(entry.offset, window, cx);
        self.navigating = false;
        // Keep the keyboard in the editor so the next Alt+Left / Alt+Right still reaches it.
        if let Some(file) = self.files.get(self.active) {
            file.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    fn place_nav_offset(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.active;
        let Some(file) = self.files.get(active) else { return };
        if file.loading {
            return;
        }
        let position = text_edits::offset_to_position(&file.editor.read(cx).value(), offset);
        self.place_cursor(active, position, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_BACK_ENTRIES, NavEntry, NavHistory};
    use std::path::PathBuf;

    fn entry(name: &str, offset: usize) -> NavEntry {
        NavEntry { path: PathBuf::from(name), offset }
    }

    #[::core::prelude::v1::test]
    fn same_position_twice_is_recorded_once() {
        let mut history = NavHistory::default();
        history.record(entry("a.rs", 1));
        history.record(entry("a.rs", 1));
        assert_eq!(history.go_back(entry("b.rs", 0)), Some(entry("a.rs", 1)));
        assert!(!history.can_go_back());
    }

    #[::core::prelude::v1::test]
    fn back_then_forward_returns_the_same_positions() {
        let mut history = NavHistory::default();
        history.record(entry("a.rs", 1));
        let back = history.go_back(entry("b.rs", 5)).unwrap();
        assert_eq!(back, entry("a.rs", 1));
        assert_eq!(history.go_forward(back), Some(entry("b.rs", 5)));
        assert!(!history.can_go_forward());
    }

    #[::core::prelude::v1::test]
    fn recording_clears_forward_history() {
        let mut history = NavHistory::default();
        history.record(entry("a.rs", 1));
        history.go_back(entry("b.rs", 2));
        history.record(entry("c.rs", 3));
        assert!(!history.can_go_forward());
    }

    #[::core::prelude::v1::test]
    fn back_is_empty_without_records() {
        let mut history = NavHistory::default();
        assert_eq!(history.go_back(entry("a.rs", 0)), None);
        assert_eq!(history.go_forward(entry("a.rs", 0)), None);
    }

    #[::core::prelude::v1::test]
    fn back_history_keeps_only_the_newest_entries() {
        let mut history = NavHistory::default();
        for offset in 0..(MAX_BACK_ENTRIES + 10) {
            history.record(entry("a.rs", offset));
        }
        let mut count = 0;
        while history.go_back(entry("a.rs", 0)).is_some() {
            count += 1;
        }
        assert_eq!(count, MAX_BACK_ENTRIES);
    }
}
