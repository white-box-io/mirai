//! Details: project, branch and status, then WORKERS, CHANGES (+/− per file) and ACTIVITY.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::details::{DetailsData, details};
use crate::data::thread_status::ThreadStatus;
use crate::look;

fn fact(label: &'static str, value: AnyElement, cx: &App) -> Div {
    h_flex().gap(px(12.)).items_center().text_size(px(12.5)).child(div().w(px(56.)).flex_none().text_color(look::muted(cx)).child(label)).child(value)
}

fn section(label: &'static str, cx: &App) -> Div {
    h_flex().items_center().pt(px(18.)).pb(px(8.)).border_t_1().border_color(look::hairline(cx)).mt(px(14.)).child(look::section_label(label, cx))
}

fn status_color(status: ThreadStatus, cx: &App) -> Hsla {
    look::status_color(status, cx).unwrap_or_else(|| look::muted(cx))
}

fn plus_minus(added: usize, removed: usize, cx: &App) -> Div {
    h_flex()
        .gap(px(6.))
        .font_family(look::mono(cx))
        .text_size(px(11.5))
        .when(added > 0, |row| row.child(div().text_color(look::green(cx)).child(format!("+{added}"))))
        .when(removed > 0, |row| row.child(div().text_color(look::red(cx)).child(format!("−{removed}"))))
}

impl MmwmWindow {
    pub(super) fn render_details_tab(&mut self, thread_id: &str, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let data = {
            let hub = self.hub.read();
            hub.thread(thread_id).map(|thread| details(&hub, thread))
        };
        let body = match data {
            Some(data) => self.details_body(data, cx).into_any_element(),
            None => div().text_color(look::muted(cx)).child("This thread is gone.").into_any_element(),
        };
        div().id("mmwm-details").size_full().overflow_y_scroll().p(px(14.)).child(body)
    }

    fn details_body(&self, data: DetailsData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mono = |text: String| div().font_family(look::mono(cx)).text_size(px(12.)).child(text).into_any_element();
        let facts = v_flex()
            .gap(px(10.))
            .child(fact("Project", div().font_weight(FontWeight::MEDIUM).child(data.project.clone()).into_any_element(), cx))
            .child(fact("Branch", mono(data.branch.clone().unwrap_or_else(|| "none".into())), cx))
            .child(fact("Status", look::mono_text(data.status.word(), 12., status_color(data.status, cx), cx).into_any_element(), cx));
        let workers = data.workers.iter().map(|worker| {
            let open = worker.thread_id.clone();
            h_flex()
                .id(SharedString::from(format!("mmwm-worker-{}", worker.thread_id)))
                .py(px(4.))
                .items_start()
                .cursor_pointer()
                .child(v_flex().flex_1().min_w_0().child(div().truncate().text_size(px(13.)).child(worker.name.clone())).child(look::mono_text(worker.agent.clone(), 11., look::muted(cx), cx)))
                .child(look::mono_text(worker.word, 11., if worker.word == "done" { look::green(cx) } else { status_color(worker.status, cx) }, cx))
                .on_click(cx.listener(move |this, _, window, cx| this.open_thread(open.clone(), window, cx)))
        });
        let changes = data.changes.iter().map(|change| {
            h_flex().py(px(3.)).items_center().child(div().flex_1().min_w_0().truncate().font_family(look::mono(cx)).text_size(px(12.)).child(change.file_name.clone())).child(plus_minus(change.added, change.removed, cx))
        });
        let activity = data.activity.iter().map(|event| {
            h_flex().py(px(3.)).gap(px(12.)).items_center().child(look::mono_text(event.time.clone(), 11., look::muted(cx), cx).w(px(36.)).flex_none()).child(div().truncate().text_size(px(12.5)).child(event.text.clone()))
        });
        v_flex()
            .child(facts)
            .when(!data.workers.is_empty(), |column| column.child(section("WORKERS", cx)).children(workers))
            .when(!data.changes.is_empty(), |column| {
                column.child(section("CHANGES", cx).child(div().flex_1()).child(plus_minus(data.added, data.removed, cx))).children(changes)
            })
            .when(!data.activity.is_empty(), |column| column.child(section("ACTIVITY", cx)).children(activity))
    }
}
