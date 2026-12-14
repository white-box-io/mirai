//! Ctrl+Shift+L: select every occurrence of the selected text (or the word at the cursor).

use std::ops::Range;

use crate::EditorPane;
use gpui_kit::*;

/// Byte ranges of every non-overlapping match of `needle` in `text`.
pub fn occurrence_ranges(text: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    text.match_indices(needle).map(|(start, found)| start..start + found.len()).collect()
}

fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    let offset = offset.min(text.len());
    let start = text[..offset].char_indices().rev().take_while(|(_, character)| is_word(*character)).last().map_or(offset, |(index, _)| index);
    let end = text[offset..].char_indices().find(|(_, character)| !is_word(*character)).map_or(text.len(), |(index, _)| offset + index);
    start..end
}

impl EditorPane {
    pub fn select_all_occurrences(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        file.editor.update(cx, |state, cx| {
            let text = state.value().to_string();
            let selected = state.selected_range();
            let target = if selected.start == selected.end { word_range_at(&text, selected.start) } else { selected };
            let mut ranges = occurrence_ranges(&text, &text[target]).into_iter();
            let Some(first) = ranges.next() else { return };
            state.set_selected_range(first, cx);
            for range in ranges {
                state.add_selection(range, cx);
            }
        });
    }
}

#[::core::prelude::v1::test]
fn finds_every_match() {
    assert_eq!(occurrence_ranges("ab ab_ ab", "ab"), vec![0..2, 3..5, 7..9]);
}

#[::core::prelude::v1::test]
fn empty_needle_has_no_matches() {
    assert!(occurrence_ranges("abc", "").is_empty());
}

#[::core::prelude::v1::test]
fn word_range_covers_word_under_cursor() {
    assert_eq!(word_range_at("let foo_1 = 2", 6), 4..9);
}
