//! One gallery box: name and group on top, the live piece in the middle, a short note below.

use crate::catalog::Piece;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::accounts::{card_radius, mono};

pub const TILE_WIDTH: f32 = 384.;
pub const TILE_GAP: f32 = 16.;
const PREVIEW_MIN_HEIGHT: f32 = 150.;

fn tile_width(wide: bool) -> Pixels {
    if wide { px(TILE_WIDTH * 2. + TILE_GAP) } else { px(TILE_WIDTH) }
}

fn tile_header(piece: &Piece, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .px_4()
        .py_3()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(theme.border)
        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(piece.name))
        .child(div().flex_1())
        .child(mono(piece.group, theme.muted_foreground, cx))
}

fn tile_preview(preview: AnyElement, cx: &App) -> Div {
    let theme = cx.theme();
    let stage = theme.background.blend(theme.foreground.opacity(if theme.mode.is_dark() { 0.03 } else { 0.02 }));
    v_flex().w_full().flex_1().min_h(px(PREVIEW_MIN_HEIGHT)).p_5().items_center().justify_center().bg(stage).child(preview)
}

fn tile_note(piece: &Piece, cx: &App) -> Div {
    let theme = cx.theme();
    div().w_full().px_4().py_2().border_t_1().border_color(theme.border).child(mono(piece.note, theme.muted_foreground, cx))
}

pub fn tile(piece: &Piece, preview: AnyElement, cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .w(tile_width(piece.wide))
        .flex_none()
        .border_1()
        .border_color(theme.border)
        .rounded(card_radius())
        .overflow_hidden()
        .bg(theme.background)
        .child(tile_header(piece, cx))
        .child(tile_preview(preview, cx))
        .child(tile_note(piece, cx))
}

pub fn tile_grid(tiles: Vec<AnyElement>) -> Div {
    h_flex().w_full().flex_wrap().items_stretch().gap(px(TILE_GAP)).children(tiles)
}
