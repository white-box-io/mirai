//! The card beside a hovered thread row: title, project, when it was updated, and status with the agent.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::thread_row::phase_color;
use crate::MmwmWindow;
use crate::data::ages;
use crate::data::projects::ThreadRowData;
use crate::look;

const CARD_WIDTH: Pixels = px(240.);

fn detail_line(icon: &'static str, text: String, cx: &App) -> Div {
    h_flex().gap(px(8.)).items_center().text_size(px(12.)).text_color(look::muted(cx)).child(ui::mirai_icon(icon).size(px(13.)).text_color(look::muted(cx))).child(div().truncate().child(text))
}

impl MmwmWindow {
    pub(super) fn render_hover_card(&self, row: &ThreadRowData, _: &mut Window, cx: &App) -> AnyElement {
        let status = h_flex()
            .gap(px(8.))
            .items_center()
            .text_size(px(12.))
            .text_color(look::muted(cx))
            .child(div().w(px(13.)).flex().justify_center().child(look::plain_dot(phase_color(row.phase, cx))))
            .child(div().truncate().child(format!("{} · {}", row.phase.label(), row.agent)));
        let card = v_flex()
            .w(CARD_WIDTH)
            .p(px(12.))
            .gap(px(6.))
            .bg(look::card_bg(cx))
            .border_1()
            .border_color(look::hairline(cx))
            .rounded(px(10.))
            .shadow(vec![BoxShadow { color: black().opacity(0.10), offset: point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(0.), inset: false }])
            .child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(row.title.clone()))
            .child(detail_line("folder", row.project_name.clone(), cx))
            .child(detail_line("clock", format!("Updated {}", ages::date_and_clock(row.updated_unix)), cx))
            .child(status);
        div().absolute().top_0().left(relative(1.)).child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(div().ml(px(10.)).child(ui::motion::pop_enter(card, SharedString::from(format!("mmwm-hover-card-{}", row.id)))))).with_priority(1)).into_any_element()
    }
}
