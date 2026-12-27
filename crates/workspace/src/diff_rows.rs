//! Row rendering for the diff view: side-by-side rows and unified lines.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::side_by_side::{Line, RowKind, SideRow};
use std::ops::Range;

pub(crate) const ROW_HEIGHT: Pixels = px(22.);
const GUTTER_WIDTH: Pixels = px(52.);
const UNIFIED_NUMBER_WIDTH: Pixels = px(44.);
const SIGN_WIDTH: Pixels = px(20.);
/// The changed words inside a modified line, drawn stronger than the line's own fill.
const PART_OPACITY: f32 = 0.24;

pub(crate) fn render_row(row: &SideRow, cx: &App) -> impl IntoElement + use<> {
    let palette = ::theme::palette(cx);
    let removed_tint = palette.removed_fill;
    let added_tint = palette.added_fill;
    let (left_tint, right_tint) = match row.kind {
        RowKind::Same => (None, None),
        RowKind::Removed => (Some(removed_tint), None),
        RowKind::Added => (None, Some(added_tint)),
        RowKind::Modified => (Some(removed_tint), Some(added_tint)),
    };
    let filler = palette.recess;
    h_flex()
        .h(ROW_HEIGHT)
        .w_full()
        .child(render_half(row.left.as_ref(), left_tint, &row.left_parts, palette.red.opacity(PART_OPACITY), filler, false, cx))
        .child(render_half(row.right.as_ref(), right_tint, &row.right_parts, palette.green.opacity(PART_OPACITY), filler, true, cx))
}

/// The line's text with its changed parts marked; parts that don't fall on character boundaries are skipped.
fn line_text(text: &str, parts: &[Range<usize>], part_color: Hsla) -> StyledText {
    let highlight = HighlightStyle { background_color: Some(part_color), ..Default::default() };
    let highlights: Vec<(Range<usize>, HighlightStyle)> = parts
        .iter()
        .filter(|range| range.start < range.end && range.end <= text.len() && text.is_char_boundary(range.start) && text.is_char_boundary(range.end))
        .map(|range| (range.clone(), highlight))
        .collect();
    StyledText::new(text.to_string()).with_highlights(highlights)
}

fn render_half(line: Option<&Line>, tint: Option<Hsla>, parts: &[Range<usize>], part_color: Hsla, filler: Hsla, divider: bool, cx: &App) -> impl IntoElement + use<> {
    let palette = ::theme::palette(cx);
    let half = h_flex().flex_1().min_w_0().h_full().overflow_hidden().when(divider, |half| half.border_l_1().border_color(palette.line));
    let Some(line) = line else { return half.bg(filler) };
    let background = tint.unwrap_or(transparent_black());
    half.bg(background)
        .child(div().w(GUTTER_WIDTH).flex_none().px_2().text_right().text_color(palette.text_muted).child(line.number.to_string()))
        .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(line_text(&line.text, parts, part_color)))
}

pub(crate) fn render_unified_line(kind: RowKind, old_number: Option<usize>, new_number: Option<usize>, text: &str, parts: &[Range<usize>], cx: &App) -> impl IntoElement + use<> {
    let palette = ::theme::palette(cx);
    let (tint, part_color, sign_color, sign) = match kind {
        RowKind::Removed => (palette.removed_fill, palette.red.opacity(PART_OPACITY), palette.red, "-"),
        RowKind::Added => (palette.added_fill, palette.green.opacity(PART_OPACITY), palette.green, "+"),
        _ => (transparent_black(), transparent_black(), palette.text_muted, ""),
    };
    h_flex()
        .h(ROW_HEIGHT)
        .w_full()
        .overflow_hidden()
        .bg(tint)
        .child(number_gutter(old_number, cx))
        .child(number_gutter(new_number, cx))
        .child(div().w(SIGN_WIDTH).flex_none().text_center().text_color(sign_color).child(sign))
        .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(line_text(text, parts, part_color)))
}

fn number_gutter(number: Option<usize>, cx: &App) -> impl IntoElement + use<> {
    let label = number.map(|value| value.to_string()).unwrap_or_default();
    div().w(UNIFIED_NUMBER_WIDTH).flex_none().px_2().text_right().text_color(::theme::palette(cx).text_muted).child(label)
}
