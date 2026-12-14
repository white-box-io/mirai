//! Ctrl+Alt+Up / Ctrl+Alt+Down: add a cursor on the line above or below the outermost cursor.

use crate::EditorPane;
use gpui_kit::*;

/// The (line, column) one line up or down, column clamped to that line's length.
pub fn cursor_on_adjacent_line(line_lengths: &[usize], line: usize, column: usize, up: bool) -> Option<(usize, usize)> {
    line_lengths.get(line)?;
    let target = if up { line.checked_sub(1)? } else { line + 1 };
    let target_length = *line_lengths.get(target)?;
    Some((target, column.min(target_length)))
}

fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    (before.matches('\n').count(), offset - line_start)
}

fn offset_of_line_column(line_lengths: &[usize], line: usize, column: usize) -> usize {
    line_lengths.iter().take(line).map(|length| length + 1).sum::<usize>() + column
}

impl EditorPane {
    pub fn add_cursor_above(&mut self, cx: &mut Context<Self>) {
        self.add_cursor_on_adjacent_line(true, cx);
    }

    pub fn add_cursor_below(&mut self, cx: &mut Context<Self>) {
        self.add_cursor_on_adjacent_line(false, cx);
    }

    fn add_cursor_on_adjacent_line(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        file.editor.update(cx, |state, cx| {
            let text = state.value().to_string();
            let offsets = state.cursor_offsets();
            let outer = if up { offsets.iter().min() } else { offsets.iter().max() };
            let Some(&outer) = outer else { return };
            let line_lengths: Vec<usize> = text.split('\n').map(str::len).collect();
            let (line, column) = line_and_column(&text, outer);
            let Some((target_line, target_column)) = cursor_on_adjacent_line(&line_lengths, line, column, up) else { return };
            let at = offset_of_line_column(&line_lengths, target_line, target_column);
            state.add_selection(at..at, cx);
        });
    }
}

#[::core::prelude::v1::test]
fn middle_line_moves_up_and_down() {
    let lengths = [5, 8, 3];
    assert_eq!(cursor_on_adjacent_line(&lengths, 1, 2, true), Some((0, 2)));
    assert_eq!(cursor_on_adjacent_line(&lengths, 1, 2, false), Some((2, 2)));
}

#[::core::prelude::v1::test]
fn first_line_up_is_none() {
    assert_eq!(cursor_on_adjacent_line(&[5, 8, 3], 0, 1, true), None);
}

#[::core::prelude::v1::test]
fn last_line_down_is_none() {
    assert_eq!(cursor_on_adjacent_line(&[5, 8, 3], 2, 1, false), None);
}

#[::core::prelude::v1::test]
fn column_clamps_to_shorter_line() {
    let lengths = [5, 2];
    assert_eq!(cursor_on_adjacent_line(&lengths, 0, 4, false), Some((1, 2)));
}
