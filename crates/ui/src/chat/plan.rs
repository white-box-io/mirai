//! The agent's step list.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::synara;

pub fn plan(steps: &[(String, String)], cx: &App) -> impl IntoElement {
    let palette = theme::palette(cx);
    let mut list = super::chat_card(cx)
        .px(px(10.))
        .py(px(8.))
        .text_size(synara::ui_size(cx))
        .child(div().text_size(synara::ui_sm_size(cx)).text_color(palette.text_muted).child(crate::PLAN_TITLE));
    for (step, status) in steps {
        let (icon, text_color) = match status.as_str() {
            "completed" => ("check-circle", palette.text_muted),
            "in_progress" => ("loader", palette.text),
            _ => ("circle", palette.text_soft),
        };
        list = list.child(
            h_flex()
                .min_h(px(24.))
                .gap(px(8.))
                .items_center()
                .child(crate::mirai_icon(icon).text_color(palette.text_muted))
                .child(div().flex_1().min_w_0().text_color(text_color).child(step.clone())),
        );
    }
    list
}
