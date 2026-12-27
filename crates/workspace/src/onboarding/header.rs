//! The tour's top bar: Mirai's logo and name, the step counter and "Skip intro".

use gpui_kit::component::h_flex;
use gpui_kit::*;

use super::Action;
use super::tokens::{HEADER_HEIGHT, hairline};
use crate::MiraiWindow;

pub(super) fn render_header(step_number: &str, step_total: &str, cx: &mut Context<MiraiWindow>) -> AnyElement {
    let palette = ::theme::palette(cx);
    h_flex()
        .w_full()
        .h(px(HEADER_HEIGHT))
        .flex_none()
        .items_center()
        .gap(px(10.))
        .pl(px(20.))
        .pr(px(24.))
        .border_b_1()
        .border_color(hairline(cx))
        .bg(palette.panel)
        .child(crate::mirai_mark::mirai_mark(px(24.), cx))
        .child(div().text_size(ui::synara::ui_lg_size(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child("Mirai"))
        .child(div().flex_1())
        .child(div().pr(px(16.)).text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(format!("{step_number} / {step_total}")))
        .child(
            div()
                .id("onboarding-skip")
                .cursor_pointer()
                .text_size(ui::synara::ui_size(cx))
                .text_color(palette.text_muted)
                .hover(move |skip| skip.text_color(palette.text))
                .child("Skip intro")
                .on_click(cx.listener(|this, _, window, cx| this.onboarding_do(Action::Skip, window, cx))),
        )
        .into_any_element()
}
