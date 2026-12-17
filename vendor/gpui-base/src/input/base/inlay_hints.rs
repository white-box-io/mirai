//! Inlay hints shown after the end of a line. They never shift text.

use std::ops::Range;

use gpui::{
    App, FontStyle, Hsla, Pixels, Point, ShapedLine, SharedString, TextAlign, TextRun, Window, point, px,
};

use super::display_map::LineLayout;
use super::layout::LastLayout;
use super::{EditorState, InputBaseState, InputExtras as _, InputModeKind, RopeExt as _};

const HINT_OPACITY: f32 = 0.7;
const LENS_OPACITY: f32 = 0.75;
const GAP_IN_SPACES: f32 = 2.;
const HINT_SEPARATOR: &str = "  ";

/// One hint. `offset` is a byte offset in the source text.
/// A hint with a `color` is painted in that colour, not italic, after the plain hints.
#[derive(Clone, Debug, PartialEq)]
pub struct InlayHint {
    pub offset: usize,
    pub text: SharedString,
    pub color: Option<Hsla>,
    /// Which set the hint belongs to; each set is replaced on its own.
    pub kind: InlayHintKind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InlayHintKind {
    /// Type and parameter hints from the language server.
    #[default]
    Type,
    /// Diagnostic messages shown at the end of their line.
    Diagnostic,
    /// Code lenses such as "5 references".
    CodeLens,
}

/// The pieces of one line, in paint order.
type HintPieces = Vec<(String, Option<Hsla>)>;

/// A hint text shaped for one buffer line, ready to paint.
pub(super) struct LineHint {
    buffer_line: usize,
    text: ShapedLine,
}

/// For each line range (start..=end, byte offsets), the hints inside it in offset
/// order, plain hints first and coloured ones after. `hints` must be sorted by offset.
fn hints_by_line(hints: &[InlayHint], line_ranges: &[Range<usize>]) -> Vec<Option<HintPieces>> {
    line_ranges
        .iter()
        .map(|range| pieces_in_range(hints, range))
        .collect()
}

fn pieces_in_range(hints: &[InlayHint], range: &Range<usize>) -> Option<HintPieces> {
    let first = hints.partition_point(|hint| hint.offset < range.start);
    let last = hints.partition_point(|hint| hint.offset <= range.end);
    if first >= last {
        return None;
    }
    let in_range = &hints[first..last];
    let plain = in_range.iter().filter(|hint| hint.color.is_none());
    let coloured = in_range.iter().filter(|hint| hint.color.is_some());
    Some(
        plain
            .chain(coloured)
            .map(|hint| (hint.text.replace('\n', " "), hint.color))
            .collect(),
    )
}

impl EditorState {
    /// Show type hints after the end of their lines. Any text edit clears them.
    /// Keeps the diagnostic lens that is already set.
    pub fn set_inlay_hints(&mut self, hints: Vec<InlayHint>, cx: &mut gpui::Context<Self>) {
        self.replace_hints_of_kind(InlayHintKind::Type, hints, cx);
    }

    /// Show code lenses (like "5 references") at the end of their lines. Keeps the other hints.
    pub fn set_code_lenses(&mut self, lenses: Vec<InlayHint>, cx: &mut gpui::Context<Self>) {
        self.replace_hints_of_kind(InlayHintKind::CodeLens, lenses, cx);
    }

    /// Show diagnostic lens entries (hints with a colour). Keeps the type hints.
    pub fn set_diagnostic_lens(&mut self, lens: Vec<InlayHint>, cx: &mut gpui::Context<Self>) {
        self.replace_hints_of_kind(InlayHintKind::Diagnostic, lens, cx);
    }

    pub fn clear_inlay_hints(&mut self, cx: &mut gpui::Context<Self>) {
        if self.extras.inlay_hints.is_empty() {
            return;
        }
        self.extras.inlay_hints.clear();
        cx.notify();
    }

    fn replace_hints_of_kind(
        &mut self,
        kind: InlayHintKind,
        new_hints: Vec<InlayHint>,
        cx: &mut gpui::Context<Self>,
    ) {
        let mut merged: Vec<InlayHint> = self
            .extras
            .inlay_hints
            .iter()
            .filter(|hint| hint.kind != kind)
            .cloned()
            .chain(new_hints.into_iter().map(|hint| InlayHint { kind, ..hint }))
            .collect();
        merged.sort_by_key(|hint| hint.offset);
        if self.extras.inlay_hints == merged {
            return;
        }
        self.extras.inlay_hints = merged;
        cx.notify();
    }
}

/// Keep hints in place across an edit: hints after it shift, hints inside it are dropped.
/// `range` is the replaced byte range, `new_len` the length of the inserted text.
pub(super) fn adjust_hints_for_edit(hints: &mut Vec<InlayHint>, range: &Range<usize>, new_len: usize) {
    hints.retain(|hint| hint.offset < range.start || hint.offset >= range.end || range.is_empty());
    for hint in hints.iter_mut() {
        if hint.offset >= range.end {
            hint.offset = hint.offset - (range.end - range.start) + new_len;
        }
    }
}

/// Shape the joined hint text of every visible line that has hints.
pub(super) fn layout_inlay_hints<M: InputModeKind>(
    state: &InputBaseState<M>,
    last_layout: &LastLayout,
    font_size: Pixels,
    ghost_active: bool,
    window: &mut Window,
) -> Vec<LineHint> {
    let hints = state.extras.inlay_hints();
    if hints.is_empty() {
        return Vec::new();
    }
    let cursor_row = state.cursor_position().line as usize;
    let buffer_lines: Vec<usize> = last_layout
        .visible_buffer_lines
        .iter()
        .copied()
        .filter(|&line| !(ghost_active && line == cursor_row))
        .collect();
    let line_ranges: Vec<Range<usize>> = buffer_lines
        .iter()
        .map(|&line| state.text.line_start_offset(line)..state.text.line_end_offset(line))
        .collect();

    let plain_color = state.editor_style.muted_foreground.opacity(HINT_OPACITY);
    let upright_font = window.text_style().font();
    let mut italic_font = upright_font.clone();
    italic_font.style = FontStyle::Italic;

    let mut line_hints = Vec::new();
    for (buffer_line, pieces) in buffer_lines.into_iter().zip(hints_by_line(hints, &line_ranges)) {
        let Some(pieces) = pieces else { continue };
        let mut text = String::new();
        let mut runs = Vec::new();
        for (index, (piece, piece_color)) in pieces.iter().enumerate() {
            let before = text.len();
            if index > 0 {
                text.push_str(HINT_SEPARATOR);
            }
            text.push_str(piece);
            runs.push(TextRun {
                len: text.len() - before,
                font: if piece_color.is_some() { upright_font.clone() } else { italic_font.clone() },
                color: piece_color.map_or(plain_color, |color| color.opacity(LENS_OPACITY)),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        let shaped = window
            .text_system()
            .shape_line(SharedString::from(text), font_size, &runs, None);
        line_hints.push(LineHint {
            buffer_line,
            text: shaped,
        });
    }
    line_hints
}

/// Paint the hint of `buffer_line` after the end of its last wrapped row.
/// `line_origin` is the top-left of the line's first row.
pub(super) fn paint_line_hint(
    line_hints: &[LineHint],
    buffer_line: usize,
    line: &LineLayout,
    line_origin: Point<Pixels>,
    last_layout: &LastLayout,
    right_edge: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(hint) = line_hints.iter().find(|hint| hint.buffer_line == buffer_line) else {
        return;
    };
    let Some(last_row) = line.wrapped_lines.last() else {
        return;
    };
    let row_count = line.wrapped_lines.len();
    let indent = if row_count > 1 { line.wrap_indent } else { px(0.) };
    let row_end_x = line_origin.x
        + last_layout.alignment_offset(line.longest_width)
        + indent
        + last_row.width;
    let hint_x = row_end_x + last_layout.space_width * GAP_IN_SPACES;
    if hint_x >= right_edge {
        return;
    }
    let hint_y = line_origin.y + last_layout.line_height * (row_count - 1) as f32;
    _ = hint.text.paint(
        point(hint_x, hint_y),
        last_layout.line_height,
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hint(offset: usize, text: &str) -> InlayHint {
        InlayHint {
            offset,
            text: text.to_string().into(),
            color: None,
            kind: InlayHintKind::Type,
        }
    }

    fn texts_by_line(hints: &[InlayHint], line_ranges: &[Range<usize>]) -> Vec<Option<String>> {
        hints_by_line(hints, line_ranges)
            .into_iter()
            .map(|pieces| {
                pieces.map(|pieces| {
                    let texts: Vec<String> = pieces.into_iter().map(|(text, _)| text).collect();
                    texts.join(HINT_SEPARATOR)
                })
            })
            .collect()
    }

    #[::core::prelude::v1::test]
    fn joins_hints_of_one_line_with_two_spaces() {
        let hints = vec![hint(3, ": i32"), hint(8, ": str")];
        let result = texts_by_line(&hints, &[0..10]);
        assert_eq!(result, vec![Some(": i32  : str".to_string())]);
    }

    #[::core::prelude::v1::test]
    fn splits_hints_between_lines() {
        let hints = vec![hint(2, "a"), hint(12, "b"), hint(14, "c")];
        let result = texts_by_line(&hints, &[0..10, 11..20]);
        assert_eq!(result, vec![Some("a".to_string()), Some("b  c".to_string())]);
    }

    #[::core::prelude::v1::test]
    fn line_without_hints_is_none() {
        let hints = vec![hint(15, "x")];
        let result = texts_by_line(&hints, &[0..10, 11..20]);
        assert_eq!(result, vec![None, Some("x".to_string())]);
    }

    #[::core::prelude::v1::test]
    fn hint_at_line_end_belongs_to_that_line() {
        let hints = vec![hint(10, "end")];
        let result = texts_by_line(&hints, &[0..10, 11..20]);
        assert_eq!(result, vec![Some("end".to_string()), None]);
    }

    #[::core::prelude::v1::test]
    fn newlines_inside_a_hint_become_spaces() {
        let hints = vec![hint(1, "a\nb")];
        let result = texts_by_line(&hints, &[0..5]);
        assert_eq!(result, vec![Some("a b".to_string())]);
    }

    #[::core::prelude::v1::test]
    fn edit_shifts_later_hints_and_drops_replaced_ones() {
        let mut hints = vec![hint(2, "a"), hint(6, "b"), hint(20, "c")];
        adjust_hints_for_edit(&mut hints, &(5..10), 2);
        assert_eq!(hints, vec![hint(2, "a"), hint(17, "c")]);
    }

    #[::core::prelude::v1::test]
    fn insert_at_hint_offset_moves_it_along() {
        let mut hints = vec![hint(4, "a")];
        adjust_hints_for_edit(&mut hints, &(4..4), 3);
        assert_eq!(hints, vec![hint(7, "a")]);
    }

    #[::core::prelude::v1::test]
    fn coloured_hint_goes_after_plain_hints() {
        let lens = InlayHint {
            offset: 5,
            text: "error".into(),
            color: Some(gpui::red()),
            kind: InlayHintKind::Diagnostic,
        };
        let hints = vec![hint(3, "a"), lens, hint(10, "b")];
        let result = texts_by_line(&hints, &[0..10]);
        assert_eq!(result, vec![Some("a  b  error".to_string())]);
    }
}
