//! The thin strip on the left, like VS Code's activity bar. It has the shell colour and no divider lines,
//! so it reads as one surface with the title bar. Icons are small and muted, the open place in the accent colour.

use crate::kit::tokens;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const STRIP_BUTTON_SIZE: Pixels = px(34.);
const STRIP_GAP: Pixels = px(6.);

pub fn strip_button(id: &'static str, icon: Icon, on: bool, cx: &App) -> Button {
    let primary = cx.theme().primary;
    let color = if on { primary } else { cx.theme().muted_foreground };
    Button::new(id)
        .ghost()
        .with_size(STRIP_BUTTON_SIZE)
        .rounded(tokens::button_radius())
        .icon(icon.size(tokens::ICON).text_color(color))
        .when(on, |button| button.bg(primary.opacity(0.12)))
}

/// A column of strip buttons.
pub fn strip_group() -> Div {
    v_flex().items_center().gap(STRIP_GAP)
}

/// The strip: `top` buttons at the top, `bottom` buttons at the bottom.
pub fn activity_bar_frame(width: Pixels, top: impl IntoElement, bottom: impl IntoElement, cx: &App) -> Div {
    v_flex().flex_none().w(width).h_full().py_2().items_center().justify_between().bg(crate::synara::shell_bg(cx)).child(top).child(bottom)
}
