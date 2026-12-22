//! mmwm's colours and sizes, all from theme roles, so light and dark themes both work.
//! Mirai's rule: everything square. Only the composer is rounded; status dots stay round.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::data::thread_status::ThreadStatus;

pub const SIDEBAR_WIDTH: Pixels = px(272.);
pub const RIGHT_PANEL_WIDTH: Pixels = px(300.);
pub const CHAT_WIDTH: Pixels = px(680.);
pub const HOME_COMPOSER_WIDTH: Pixels = px(720.);
pub const DOT: Pixels = px(7.);

/// The window behind the cards (`#f9f9f9` in Synara Light).
pub fn shell_bg(cx: &App) -> Hsla {
    ui::synara::shell_bg(cx)
}

/// The white content cards.
pub fn card_bg(cx: &App) -> Hsla {
    cx.theme().background
}

/// Card and row edges: ink at 7% (light) or white at 9% (dark).
pub fn hairline(cx: &App) -> Hsla {
    if cx.theme().mode.is_dark() { white().opacity(0.09) } else { cx.theme().foreground.opacity(0.07) }
}

/// A slightly stronger edge for boxes inside the chat (user message, IN/OUT, diff).
pub fn box_edge(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.12)
}

pub fn ink(cx: &App) -> Hsla {
    cx.theme().foreground
}

pub fn muted(cx: &App) -> Hsla {
    cx.theme().muted_foreground
}

/// Quieter than muted: dotted fills and hints.
pub fn faint(cx: &App) -> Hsla {
    cx.theme().muted_foreground.opacity(0.6)
}

/// Selected sidebar row.
pub fn selected_fill(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.06)
}

/// Hovered row.
pub fn hover_fill(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.04)
}

/// The soft fill of boxes in the chat (`#fafafa`).
pub fn soft_fill(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.025)
}

/// The composer's outer ring (`#f4f4f4`).
pub fn ring_fill(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.045)
}

/// Links, file paths and times in the chat.
pub fn accent(cx: &App) -> Hsla {
    ui::kit::tokens::accent(cx)
}

pub fn amber(cx: &App) -> Hsla {
    cx.theme().warning
}

pub fn blue(cx: &App) -> Hsla {
    cx.theme().info
}

pub fn green(cx: &App) -> Hsla {
    cx.theme().success
}

pub fn red(cx: &App) -> Hsla {
    cx.theme().danger
}

pub fn mono(cx: &App) -> SharedString {
    cx.theme().mono_font_family.clone()
}

/// Amber waits on you, blue works, red failed; idle has no dot.
pub fn status_color(status: ThreadStatus, cx: &App) -> Option<Hsla> {
    match status {
        ThreadStatus::NeedsYou => Some(amber(cx)),
        ThreadStatus::Working => Some(blue(cx)),
        ThreadStatus::Failed => Some(red(cx)),
        ThreadStatus::Idle => None,
    }
}

/// A round 7 px dot with a soft glow of its own colour.
pub fn glow_dot(color: Hsla) -> Div {
    div().size(DOT).flex_none().rounded_full().bg(color).shadow(vec![BoxShadow { color: color.opacity(0.55), offset: point(px(0.), px(0.)), blur_radius: px(6.), spread_radius: px(0.), inset: false }])
}

/// A plain round dot (timeline).
pub fn plain_dot(color: Hsla) -> Div {
    div().size(DOT).flex_none().rounded_full().bg(color)
}

/// Mono text in a given size and colour ("3 waiting", "PROJECTS", times).
pub fn mono_text(text: impl Into<SharedString>, size: f32, color: Hsla, cx: &App) -> Div {
    div().font_family(mono(cx)).text_size(px(size)).text_color(color).child(text.into())
}

/// A small uppercase section label ("PROJECTS", "WORKERS").
pub fn section_label(text: &'static str, cx: &App) -> Div {
    mono_text(text, 11., muted(cx), cx)
}

/// A square outline button look used across mmwm (Open IDE, answers, Send back).
pub fn outline_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let hover = hover_fill(cx);
    div()
        .id(id)
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .border_1()
        .border_color(box_edge(cx))
        .bg(card_bg(cx))
        .text_size(px(12.5))
        .text_color(ink(cx))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(label.into())
}

/// The filled ink button (Approve, the first answer).
pub fn ink_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (fill, text) = (theme.foreground, theme.background);
    div()
        .id(id)
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .bg(fill)
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(text)
        .cursor_pointer()
        .hover(move |style| style.bg(fill.opacity(0.88)))
        .child(label.into())
}

/// A square ghost icon button (title bar, row actions).
pub fn icon_button(id: impl Into<ElementId>, icon: &'static str, size: f32, cx: &App) -> Stateful<Div> {
    let hover = hover_fill(cx);
    div()
        .id(id)
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(ui::mirai_icon(icon).size(px(15.)).text_color(muted(cx)))
}
