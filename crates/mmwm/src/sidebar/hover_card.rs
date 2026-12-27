//! The card beside a thread row the mouse rests on: the full title, its state, project, agent and last use.

use gpui_kit::component::h_flex;
use gpui_kit::*;
use ui::kit::menu::popover_surface;

use crate::MmwmWindow;
use crate::data::ages;
use crate::data::projects::ThreadRowData;
use crate::kit::{provider_logo, status_ring};
use crate::look;

const CARD_WIDTH: Pixels = px(272.);

fn detail_line(mark: AnyElement, text: String, cx: &App) -> Div {
    h_flex().gap(px(8.)).items_center().text_size(look::TEXT_SMALL).text_color(look::muted(cx)).child(div().w(px(14.)).flex().justify_center().child(mark)).child(div().min_w_0().truncate().child(text))
}

fn small_icon(name: &'static str, cx: &App) -> AnyElement {
    ui::mirai_icon(name).text_color(look::muted(cx)).into_any_element()
}

impl MmwmWindow {
    pub(super) fn render_hover_card(&self, row: &ThreadRowData, cx: &App) -> AnyElement {
        let branch = row.worktree.clone().map(|branch| detail_line(small_icon("branch", cx), branch, cx));
        let last_step = (!row.last_step.trim().is_empty()).then(|| detail_line(small_icon("activity", cx), row.last_step.clone(), cx));
        let card = popover_surface(cx)
            .w(CARD_WIDTH)
            .p(px(12.))
            .gap(px(6.))
            .child(div().text_size(look::TEXT_UI).font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(row.title.clone()))
            .child(detail_line(status_ring(row.phase, self.frame, cx).into_any_element(), row.phase.label().into(), cx))
            .child(detail_line(small_icon("folder", cx), row.project_name.clone(), cx))
            .children(branch)
            .child(detail_line(provider_logo(&row.provider, px(13.), cx), row.agent.clone(), cx))
            .child(detail_line(small_icon("clock", cx), ages::date_and_clock(row.updated_unix), cx))
            .children(last_step);
        let card = ui::motion::pop_enter(card, SharedString::from(format!("mmwm-hover-card-{}", row.id)));
        div().absolute().top_0().left(relative(1.)).child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(div().ml(px(16.)).child(card))).with_priority(1)).into_any_element()
    }
}
