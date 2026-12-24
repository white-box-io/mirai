//! Square buttons, 28 px high: one ink button per screen for the main action, outline for the others, ghost
//! for quiet ones, and icon buttons that say what they do in a tooltip. Each dips a little while pressed.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use crate::look;

const PRESSED_OPACITY: f32 = 0.72;

fn button_base(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .h(look::ROW_HEIGHT)
        .px(px(12.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .text_size(look::TEXT_UI)
        .whitespace_nowrap()
        .cursor_pointer()
        .active(|style| style.opacity(PRESSED_OPACITY))
}

pub fn outline_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    button_base(id).border_1().border_color(look::box_edge(cx)).text_color(look::ink(cx)).hover(move |style| style.bg(hover)).child(label.into())
}

pub fn ink_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let (fill, text) = (cx.theme().foreground, cx.theme().background);
    button_base(id).bg(fill).font_weight(FontWeight::SEMIBOLD).text_color(text).hover(move |style| style.bg(fill.opacity(0.88))).child(label.into())
}

pub fn ghost_button(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    button_base(id)
        .px(px(8.))
        .text_color(look::ink(cx))
        .hover(move |style| style.bg(hover))
        .child(ui::mirai_icon(icon).size(px(14.)).text_color(look::muted(cx)))
        .child(label.into())
}

/// An icon alone; `tip` says what it does.
pub fn icon_button(id: impl Into<ElementId>, icon: &'static str, tip: impl Into<SharedString>, size: f32, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    let tip = tip.into();
    div()
        .id(id)
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .active(|style| style.opacity(PRESSED_OPACITY))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .child(ui::mirai_icon(icon).size(px(14.)).text_color(look::muted(cx)))
}
