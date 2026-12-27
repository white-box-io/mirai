//! One choice in a row of views (sidebar lists, filters, diff layout), drawn as a v2 tab.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::tabs::{TAB_HEIGHT, raised_tab_fill};
use ui::kit::tokens;

use crate::look;

/// Chain `.on_click(..)`; a count goes in as another child.
pub fn segment(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool, cx: &App) -> Stateful<Div> {
    let (hover, soft, ink) = (look::hover_fill(cx), look::text_soft(cx), look::ink(cx));
    div()
        .id(id)
        .flex()
        .flex_none()
        .h(TAB_HEIGHT)
        .px(px(9.))
        .gap(px(6.))
        .items_center()
        .rounded(tokens::radius_lg())
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .text_size(look::TEXT_UI)
        .font_weight(FontWeight::MEDIUM)
        .map(|tab| match active {
            true => raised_tab_fill(tab, cx).text_color(ink),
            false => tab.text_color(look::muted(cx)).hover(move |tab| tab.bg(hover).text_color(soft)),
        })
        .child(label.into())
}
