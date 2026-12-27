//! The v2 buttons, 28 px high: one primary button per page for the main action, raised for the others, ghost
//! for quiet ones, and icon buttons that say what they do in a tooltip. Each dips a little while pressed.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use ui::kit::shell::icon_button::hover_icon;
use ui::kit::tokens;

use crate::look;

const PRESSED_OPACITY: f32 = 0.72;

fn button_base(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .h(look::ROW_HEIGHT)
        .px(px(10.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(tokens::radius_md())
        .text_size(look::TEXT_SMALL)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .active(|style| style.opacity(PRESSED_OPACITY))
}

pub fn outline_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let hover = look::selected_fill(cx);
    button_base(id).bg(look::raised(cx)).border_1().border_color(look::box_edge(cx)).text_color(look::ink(cx)).hover(move |style| style.bg(hover)).child(label.into())
}

pub fn ink_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let (fill, text) = (look::ink(cx), look::shell_bg(cx));
    button_base(id).bg(fill).text_color(text).hover(move |style| style.bg(fill.opacity(0.88))).child(label.into())
}

pub fn ghost_button(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    button_base(id)
        .px(px(8.))
        .text_color(look::text_soft(cx))
        .hover(move |style| style.bg(hover))
        .child(ui::mirai_icon(icon).text_color(look::muted(cx)))
        .child(label.into())
}

/// An icon alone; `tip` says what it does.
pub fn icon_button(id: impl Into<ElementId>, icon: &'static str, tip: impl Into<SharedString>, size: f32, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    let tip = tip.into();
    let id = id.into();
    let group = SharedString::from(format!("mmwm-icon-{id}"));
    div()
        .id(id)
        .group(group.clone())
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius_md())
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .active(|style| style.opacity(PRESSED_OPACITY))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .child(hover_icon(icon, look::muted(cx), look::ink(cx), group))
}
