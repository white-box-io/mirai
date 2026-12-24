//! Send and "+" buttons of the message box.

use super::{ACTION, tokens};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::*;

/// Send and Stop are one matching pair, like work mode's: the same 28 px button with one flat fill and a small mark.
/// Empty: soft gray fill with a muted arrow. With text: ink fill with an arrow. Running: ink fill with a stop square.
pub fn send_button(id: impl Into<ElementId>, running: bool, has_text: bool, theme: &Theme) -> Button {
    let button = Button::new(id).ghost().with_size(Size::Size(ACTION)).rounded(tokens::button_radius());
    let ink = |button: Button| button.bg(theme.foreground).text_color(theme.background).hover(|style| style.opacity(0.85));
    if running {
        ink(button).icon(crate::mirai_icon("stop").text_color(theme.background)).tooltip("Stop (Esc). Typing and Enter queue your next message.")
    } else if has_text {
        ink(button).icon(crate::mirai_icon("arrow-up").text_color(theme.background)).tooltip("Send (Enter)")
    } else {
        button.bg(theme.secondary).text_color(theme.muted_foreground).icon(crate::mirai_icon("arrow-up").text_color(theme.muted_foreground)).tooltip("Send (Enter)")
    }
}

/// The 28 px square "+" button.
pub fn add_button(id: impl Into<ElementId>, theme: &Theme) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Size(ACTION))
        .icon(crate::mirai_icon("new-thread").size(tokens::ICON).text_color(theme.muted_foreground))
        .rounded(tokens::button_radius())
        .text_color(theme.muted_foreground)
        .tooltip("Add")
}
