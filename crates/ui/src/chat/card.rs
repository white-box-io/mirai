//! The one card of the conversation: edit card, permission, plan, errors and notices.

use crate::kit::tokens;
use gpui_kit::component::v_flex;
use gpui_kit::*;

/// Recessed fill, 1 px line edge, radius 10. Padding is the caller's.
pub fn chat_card(cx: &App) -> Div {
    let palette = theme::palette(cx);
    v_flex().w_full().min_w_0().bg(palette.recess).border_1().border_color(palette.line).rounded(tokens::radius_xl()).overflow_hidden()
}
