//! Send and "+" buttons of the message box.

use super::{CONTROL, SEND_SIZE, tokens};
use crate::kit::shell::icon_button::hover_icon;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The round blue Send. While the agent runs it is Stop, the same button with a square.
/// With nothing typed it is a step quieter, so it reads as not ready yet.
pub fn send_button(id: impl Into<ElementId>, running: bool, has_text: bool, cx: &App) -> Button {
    let palette = theme::palette(cx);
    let (icon, tooltip) = if running { ("stop", "Stop (Esc). Enter queues your next message") } else { ("send", "Send (Enter)") };
    let shadow = |color: Hsla, offset_y: f32, sigma: f32, inset: bool| BoxShadow { color, offset: point(px(0.), px(offset_y)), blur_radius: px(sigma), spread_radius: px(0.), inset };
    Button::new(id)
        .ghost()
        .with_size(SEND_SIZE)
        .rounded(tokens::corner(16.))
        .bg(linear_gradient(180., linear_color_stop(palette.send_top, 0.), linear_color_stop(palette.send_bottom, 1.)))
        .shadow(vec![shadow(palette.send_glow, 2., 4., false), shadow(white().opacity(0.25), 1., 0., true)])
        .hover(|button| button.opacity(0.9))
        .when(!running && !has_text, |button| button.opacity(0.85))
        .icon(crate::mirai_icon(icon).text_color(white()))
        .tooltip(tooltip)
}

/// The one main action of a form or page footer (Start team): the same blue as Send, white text.
pub fn accent_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Button {
    let palette = theme::palette(cx);
    let shadow = |color: Hsla, offset_y: f32, sigma: f32, inset: bool| BoxShadow { color, offset: point(px(0.), px(offset_y)), blur_radius: px(sigma), spread_radius: px(0.), inset };
    Button::new(id)
        .ghost()
        .h(px(32.))
        .px(px(14.))
        .rounded(tokens::radius_lg())
        .bg(linear_gradient(180., linear_color_stop(palette.send_top, 0.), linear_color_stop(palette.send_bottom, 1.)))
        .shadow(vec![shadow(palette.send_glow, 1., 2., false), shadow(white().opacity(0.25), 1., 0., true)])
        .text_color(white())
        .font_weight(FontWeight::MEDIUM)
        .hover(|button| button.opacity(0.92))
        .label(label.into())
}

/// The attach button, as tall as the chips beside it.
pub fn add_button(id: impl Into<ElementId>, cx: &App) -> Button {
    let palette = theme::palette(cx);
    let id = id.into();
    let group = SharedString::from(format!("composer-add-{id}"));
    Button::new(id)
        .ghost()
        .h(CONTROL)
        .px(tokens::CHIP_PADDING_X)
        .rounded(tokens::button_radius())
        .group(group.clone())
        .child(hover_icon("attach", palette.text_muted, palette.text, group))
        .tooltip("Attach files, prompts and more")
}
