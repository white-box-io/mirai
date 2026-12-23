//! Bookmarks, like VS Code's Bookmarks extension: Ctrl+Alt+K marks or unmarks the caret's line, Ctrl+Alt+L and
//! Ctrl+Alt+J jump to the next and previous mark (wrapping round). A marked line gets a soft tint and a mark on the
//! scrollbar. The marks follow edits; they live as long as the tab is open.

use std::ops::Range;

use gpui_component::input::{OverviewRulerDecoration, OverviewRulerDecorationCollection, OverviewRulerLane, RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::EditorPane;

actions!(editor_pane, [ToggleBookmark, NextBookmark, PreviousBookmark, ClearBookmarks]);

#[derive(Default)]
pub(crate) struct Bookmarks {
    tints: Option<RangeDecorationCollection>,
    ruler: Option<OverviewRulerDecorationCollection>,
}

/// The byte range of the line holding `offset`, newline included when there is one (so an empty line shows too).
pub(crate) fn line_at(text: &str, offset: usize) -> Range<usize> {
    let offset = offset.min(text.len());
    let start = text[..offset].rfind('\n').map(|at| at + 1).unwrap_or(0);
    let end = text[start..].find('\n').map(|at| start + at + 1).unwrap_or(text.len());
    start..end
}

/// The marks after toggling the caret's line: removed when one starts on that line, else added in order.
pub(crate) fn toggled(marks: &[Range<usize>], line: Range<usize>) -> Vec<Range<usize>> {
    let on_line = |mark: &Range<usize>| mark.start >= line.start && mark.start < line.end.max(line.start + 1);
    if marks.iter().any(on_line) {
        return marks.iter().filter(|mark| !on_line(mark)).cloned().collect();
    }
    let mut marks = marks.to_vec();
    marks.push(line);
    marks.sort_by_key(|mark| mark.start);
    marks
}

/// Where the next (or previous) mark starts, wrapping round; None with no marks.
pub(crate) fn next_mark(marks: &[Range<usize>], cursor: usize, forward: bool, line_start: usize) -> Option<usize> {
    let mut starts: Vec<usize> = marks.iter().map(|mark| mark.start).collect();
    starts.sort_unstable();
    starts.dedup();
    if forward {
        starts.iter().copied().find(|&start| start > cursor.max(line_start)).or_else(|| starts.first().copied())
    } else {
        starts.iter().rev().copied().find(|&start| start < line_start).or_else(|| starts.last().copied())
    }
}

impl EditorPane {
    fn bookmark_marks(&self, cx: &App) -> Vec<Range<usize>> {
        self.files.get(self.active).and_then(|file| file.bookmarks.tints.as_ref()).map(|tints| tints.get_ranges(cx)).unwrap_or_default()
    }

    fn set_bookmark_marks(&mut self, marks: Vec<Range<usize>>, cx: &mut Context<Self>) {
        let color = cx.theme().blue;
        let Some(file) = self.files.get_mut(self.active) else { return };
        let tints: Vec<RangeDecoration> = marks.iter().map(|mark| RangeDecoration::new(mark.clone()).with_style(RangeDecorationStyle::Fill).with_color(color.opacity(0.12))).collect();
        let ruler: Vec<OverviewRulerDecoration> = marks.iter().map(|mark| OverviewRulerDecoration::new(mark.clone()).with_lane(OverviewRulerLane::Full).with_color(color)).collect();
        match &file.bookmarks.tints {
            Some(collection) => collection.set(tints, cx),
            None => file.bookmarks.tints = Some(file.editor.update(cx, |state, cx| state.create_range_decorations_collection(tints, cx))),
        }
        match &file.bookmarks.ruler {
            Some(collection) => collection.set(ruler, cx),
            None => file.bookmarks.ruler = Some(file.editor.update(cx, |state, cx| state.create_overview_ruler_decorations_collection(ruler, cx))),
        }
        cx.notify();
    }

    pub(crate) fn toggle_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        let state = file.editor.read(cx);
        let line = line_at(&state.value(), state.cursor());
        let marks = toggled(&self.bookmark_marks(cx), line);
        self.set_bookmark_marks(marks, cx);
    }

    pub(crate) fn clear_bookmarks(&mut self, cx: &mut Context<Self>) {
        self.set_bookmark_marks(Vec::new(), cx);
    }

    pub(crate) fn jump_to_bookmark(&mut self, forward: bool, cx: &mut Context<Self>) {
        let marks = self.bookmark_marks(cx);
        let Some(file) = self.files.get(self.active) else { return };
        let state = file.editor.read(cx);
        let cursor = state.cursor();
        let line_start = line_at(&state.value(), cursor).start;
        let Some(target) = next_mark(&marks, cursor, forward, line_start) else { return };
        file.editor.update(cx, |state, cx| state.set_selected_range(target..target, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn toggle_and_walk_the_marks() {
        let text = "one\ntwo\n\nfour";
        let two = line_at(text, 5);
        assert_eq!(two, 4..8);
        assert_eq!(line_at(text, 8), 8..9);
        let marks = toggled(&[], two.clone());
        let marks = toggled(&marks, line_at(text, 10));
        assert_eq!(marks, vec![4..8, 9..13]);
        assert_eq!(toggled(&marks, line_at(text, 6)), vec![9..13]);
        assert_eq!(next_mark(&marks, 0, true, 0), Some(4));
        assert_eq!(next_mark(&marks, 5, true, 4), Some(9));
        assert_eq!(next_mark(&marks, 10, true, 9), Some(4));
        assert_eq!(next_mark(&marks, 5, false, 4), Some(9));
        assert_eq!(next_mark(&[], 5, false, 4), None);
    }
}
