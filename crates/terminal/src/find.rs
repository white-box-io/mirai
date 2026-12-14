use super::*;

/// A run of cells on one grid row (line is negative inside the scrollback).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct FindMatch {
    pub line: i32,
    pub start: usize,
    pub end: usize,
}

#[derive(Default)]
pub(super) struct FindState {
    pub query: String,
    pub matches: Vec<FindMatch>,
    pub current: usize,
}

/// What paint_grid draws on top of the text: the visible matches, which one is current, the hovered link.
#[derive(Default)]
pub(super) struct GridOverlay {
    pub matches: Vec<FindMatch>,
    pub current: Option<FindMatch>,
    pub link: Option<FindMatch>,
}

/// Every case-insensitive hit of `query` in the rows. Rows are (line number, text).
pub(super) fn find_in_rows(rows: &[(i32, String)], query: &str) -> Vec<FindMatch> {
    let needle: Vec<char> = query.chars().map(|character| character.to_ascii_lowercase()).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for (line, text) in rows {
        let hay: Vec<char> = text.chars().map(|character| character.to_ascii_lowercase()).collect();
        let mut start = 0;
        while start + needle.len() <= hay.len() {
            if hay[start..start + needle.len()] == needle[..] {
                matches.push(FindMatch { line: *line, start, end: start + needle.len() });
                start += needle.len();
            } else {
                start += 1;
            }
        }
    }
    matches
}

/// The index after `current`, wrapping; `forward` false goes backwards.
pub(super) fn step_index(current: usize, count: usize, forward: bool) -> usize {
    if count == 0 {
        0
    } else if forward {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    }
}

impl TerminalView {
    pub(super) fn open_find(&mut self, cx: &mut Context<Self>) {
        if self.find.is_none() {
            self.find = Some(FindState::default());
        }
        cx.notify();
    }

    fn close_find(&mut self, cx: &mut Context<Self>) {
        self.find = None;
        cx.notify();
    }

    fn all_rows(&self) -> Vec<(i32, String)> {
        let (first, last) = {
            let term = self.term.lock();
            (-(term.grid().history_size() as i32), term.screen_lines() as i32)
        };
        (first..last).map(|line| (line, self.row_text(line))).collect()
    }

    fn refresh_matches(&mut self) {
        let query = self.find.as_ref().map(|find| find.query.clone()).unwrap_or_default();
        let matches = find_in_rows(&self.all_rows(), &query);
        if let Some(find) = self.find.as_mut() {
            find.current = matches.len().saturating_sub(1);
            find.matches = matches;
        }
        self.scroll_to_current_match();
    }

    fn step_match(&mut self, forward: bool) {
        if let Some(find) = self.find.as_mut() {
            find.current = step_index(find.current, find.matches.len(), forward);
        }
        self.scroll_to_current_match();
    }

    fn scroll_to_current_match(&mut self) {
        let Some(line) = self.find.as_ref().and_then(|find| find.matches.get(find.current)).map(|found| found.line) else { return };
        let mut term = self.term.lock();
        let history = term.grid().history_size() as i32;
        let lines = term.screen_lines() as i32;
        let current_offset = term.grid().display_offset() as i32;
        if (0..lines).contains(&(line + current_offset)) {
            return;
        }
        let wanted_offset = (lines / 2 - line).clamp(0, history);
        term.scroll_display(Scroll::Delta(wanted_offset - current_offset));
    }

    /// Handles a key while the find bar is open. Returns true when the key was used.
    pub(super) fn handle_find_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        if self.find.is_none() {
            return false;
        }
        match keystroke.key.as_str() {
            "escape" => self.close_find(cx),
            "enter" => self.step_match(!keystroke.modifiers.shift),
            "backspace" => {
                if let Some(find) = self.find.as_mut() {
                    find.query.pop();
                }
                self.refresh_matches();
            }
            _ => {
                let Some(typed) = keystroke.key_char.clone().filter(|_| !keystroke.modifiers.control && !keystroke.modifiers.alt) else {
                    return false;
                };
                if let Some(find) = self.find.as_mut() {
                    find.query.push_str(&typed);
                }
                self.refresh_matches();
            }
        }
        cx.notify();
        true
    }

    pub(super) fn grid_overlay(&self, lines: usize) -> GridOverlay {
        let display_offset = self.term.lock().grid().display_offset() as i32;
        let on_screen = |found: &FindMatch| (0..lines as i32).contains(&(found.line + display_offset));
        let (matches, current) = match &self.find {
            Some(find) => (
                find.matches.iter().copied().filter(on_screen).collect(),
                find.matches.get(find.current).copied(),
            ),
            None => (Vec::new(), None),
        };
        GridOverlay { matches, current, link: self.hover_link }
    }

    pub(super) fn find_bar_text(&self) -> Option<String> {
        let find = self.find.as_ref()?;
        let position = if find.matches.is_empty() { "no matches".to_string() } else { format!("{}/{}", find.current + 1, find.matches.len()) };
        Some(format!("Find: {}|   {position}   Enter next, Shift+Enter prev, Esc close", find.query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn finds_matches_ignoring_case() {
        let rows = vec![(-1, "Hello hello".to_string()), (0, "nothing".to_string())];
        let matches = find_in_rows(&rows, "HELLO");
        assert_eq!(matches, vec![FindMatch { line: -1, start: 0, end: 5 }, FindMatch { line: -1, start: 6, end: 11 }]);
    }

    #[::core::prelude::v1::test]
    fn empty_query_finds_nothing() {
        assert!(find_in_rows(&[(0, "abc".to_string())], "").is_empty());
    }

    #[::core::prelude::v1::test]
    fn stepping_wraps_both_ways() {
        assert_eq!(step_index(2, 3, true), 0);
        assert_eq!(step_index(0, 3, false), 2);
        assert_eq!(step_index(0, 0, true), 0);
    }
}
