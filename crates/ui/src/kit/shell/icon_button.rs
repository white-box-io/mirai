//! The one icon button of the app's chrome (`.iconbtn` in the v2 frames): 28 × 26 px, radius 7, a quiet 16 px icon
//! that lights up on hover. Chain `.tooltip(..)` and `.on_click(..)` or `.dropdown_menu(..)`.

use crate::kit::tokens;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const WIDTH: Pixels = px(28.);
const HEIGHT: Pixels = px(26.);

/// `on` marks a button whose panel or menu is open: the icon is one step brighter.
pub fn icon_button(id: impl Into<ElementId>, icon: &'static str, on: bool, cx: &App) -> Button {
    let palette = theme::palette(cx);
    let id = id.into();
    let group = SharedString::from(format!("icon-button-{id}"));
    let color = if on { palette.text_soft } else { palette.text_muted };
    Button::new(id).ghost().w(WIDTH).h(HEIGHT).px(px(0.)).rounded(tokens::radius_md()).group(group.clone()).child(hover_icon(icon, color, palette.text, group))
}

/// The same button, 26 × 26 px, for a panel's header.
pub fn small_icon_button(id: impl Into<ElementId>, icon: &'static str, cx: &App) -> Button {
    icon_button(id, icon, false, cx).w(HEIGHT)
}

/// The button with its menu open: it keeps the hover fill.
pub fn held_icon_button(id: impl Into<ElementId>, icon: &'static str, held: bool, cx: &App) -> Button {
    icon_button(id, icon, held, cx).when(held, |button| button.bg(theme::palette(cx).hover))
}

/// A 16 px icon that takes `hovered` while its `group` is under the pointer.
pub fn hover_icon(icon: &'static str, resting: Hsla, hovered: Hsla, group: SharedString) -> Svg {
    svg().path(format!("mirai-icons/{icon}.svg")).size(tokens::ICON).flex_none().text_color(resting).group_hover(group, move |icon| icon.text_color(hovered))
}

/// The 1 × 14 px line between groups of buttons in the top bar.
pub fn bar_separator(cx: &App) -> Div {
    div().flex_none().w(tokens::ONE_PX).h(px(14.)).bg(theme::palette(cx).line_strong)
}
