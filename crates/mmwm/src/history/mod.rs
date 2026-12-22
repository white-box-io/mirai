//! History: every thread you started, archived ones too, grouped by day, newest first.
//! A click opens it; an archived thread can be brought back.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::ages::day_label;
use crate::data::projects::ThreadRowData;
use crate::look;

const PAGE_WIDTH: Pixels = px(640.);

impl MmwmWindow {
    pub(crate) fn render_history(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = self.snapshot.history.clone();
        let mut column = v_flex().w_full().max_w(PAGE_WIDTH).child(div().text_size(px(22.)).mb(px(16.)).child("History"));
        let mut last_day = String::new();
        for (index, (row, archived)) in rows.iter().enumerate() {
            let day = day_label(row.updated_unix);
            if day != last_day {
                column = column.child(div().pt(px(14.)).pb(px(6.)).child(look::mono_text(day.to_uppercase(), 11., look::muted(cx), cx)));
                last_day = day;
            }
            column = column.child(self.history_row(index, row, *archived, cx));
        }
        if rows.is_empty() {
            column = column.child(div().text_color(look::muted(cx)).child("No threads yet."));
        }
        div().id("mmwm-history").size_full().overflow_y_scroll().child(h_flex().w_full().justify_center().px(px(24.)).pt(px(48.)).pb(px(24.)).child(column))
    }

    fn history_row(&self, index: usize, row: &ThreadRowData, archived: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hover = look::hover_fill(cx);
        let (open_id, restore_id) = (row.id.clone(), row.id.clone());
        let restore = archived.then(|| {
            look::outline_button(("mmwm-history-restore", index), "Restore", cx).on_click(cx.listener(move |this, _, _, cx| {
                this.hub.send(HubCall::ThreadArchive { thread_id: restore_id.clone(), archived: false });
                cx.stop_propagation();
            }))
        });
        h_flex()
            .id(("mmwm-history-row", index))
            .h(px(34.))
            .px(px(10.))
            .gap(px(10.))
            .items_center()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).when(archived, |title| title.text_color(look::muted(cx))).child(row.title.clone()))
            .child(look::mono_text(row.project_name.clone(), 11., look::muted(cx), cx))
            .children(restore)
            .child(look::mono_text(row.age.clone(), 11., look::faint(cx), cx).w(px(32.)).flex_none())
            .on_click(cx.listener(move |this, _, window, cx| this.open_thread(open_id.clone(), window, cx)))
    }
}
