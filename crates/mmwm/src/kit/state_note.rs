//! The empty, loading and error states: an icon, one line and, when there is something to do, its button.

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::look;

pub fn state_note(icon: &'static str, line: impl Into<SharedString>, action: Option<Stateful<Div>>, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px(px(24.))
        .py(px(16.))
        .child(ui::mirai_icon(icon).text_color(look::muted(cx)))
        .child(div().text_center().child(look::small(line, cx)))
        .children(action)
}
