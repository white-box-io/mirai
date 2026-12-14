//! Send, queue and "+" buttons of the message box.

use super::{ACTION, tokens};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::*;

/// Send: 28 px, bright fill with a dark arrow; 40% opacity when empty. A filled square while running.
pub fn send_button(id: impl Into<ElementId>, running: bool, has_text: bool, theme: &Theme) -> Button {
    let button = Button::new(id).ghost().with_size(Size::Size(ACTION)).rounded(tokens::BUTTON_RADIUS).bg(theme.foreground).text_color(theme.background);
    if running {
        button.icon(crate::mirai_icon("stop").text_color(theme.background)).tooltip("Stop (Esc). Enter queues your message.")
    } else {
        button.icon(crate::mirai_icon("send").text_color(theme.background)).opacity(if has_text { 1. } else { 0.4 }).tooltip("Send (Enter)")
    }
}

/// Queues the message; it is sent when the running turn ends.
pub fn queue_button(id: impl Into<ElementId>, has_text: bool, theme: &Theme) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Size(ACTION))
        .icon(crate::mirai_icon("queue").size(tokens::ICON).text_color(theme.muted_foreground))
        .rounded(tokens::BUTTON_RADIUS)
        .border_1()
        .border_color(crate::synara::hairline(theme))
        .opacity(if has_text { 1. } else { 0.5 })
        .tooltip("Send after the current reply (Alt+Enter)")
}

/// The 28 px square "+" button with a hairline border.
pub fn add_button(id: impl Into<ElementId>, theme: &Theme) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Size(ACTION))
        .icon(crate::mirai_icon("new-thread").size(tokens::ICON).text_color(theme.muted_foreground))
        .rounded(tokens::BUTTON_RADIUS)
        .border_1()
        .border_color(crate::synara::hairline(theme))
        .text_color(theme.muted_foreground)
        .tooltip("Add")
}
