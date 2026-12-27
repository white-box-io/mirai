//! The left list of Needs you, by group: what asks you, what is ready for review, what failed.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::needs_you::{NeedGroup, NeedItem, summary_line};
use crate::data::thread_status::RowPhase;
use crate::kit::{Sound, outline_button, play, provider_logo, state_note, status_ring};
use crate::look;

const LIST_WIDTH: Pixels = px(400.);

pub(super) fn group_phase(group: NeedGroup) -> RowPhase {
    match group {
        NeedGroup::AsksYou => RowPhase::Question,
        NeedGroup::ReadyForReview => RowPhase::Review,
        NeedGroup::Failed => RowPhase::Failed,
    }
}

impl MmwmWindow {
    pub(crate) fn render_needs_you(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let items = self.waiting_items();
        let picked = self.picked_index(&items);
        let header = h_flex()
            .h(look::PAGE_HEADER_HEIGHT)
            .flex_none()
            .px(px(12.))
            .items_center()
            .border_b_1()
            .border_color(look::hairline(cx))
            .child(look::two_tone("Needs you.", summary_line(&items), look::TEXT_READING, cx));
        let page = v_flex().size_full().child(header);
        let Some(item) = items.get(picked) else {
            let start = outline_button("mmwm-needs-new", "New thread", cx).on_click(cx.listener(|this, _, window, cx| this.start_new_thread(None, window, cx)));
            return page.child(state_note("check-circle", "Questions, reviews and failures from every project show here.", Some(start), cx));
        };
        let detail = self.render_need_detail(item, cx);
        page.child(h_flex().flex_1().min_h_0().w_full().items_stretch().child(self.render_need_list(&items, picked, cx)).child(detail))
    }

    fn render_need_list(&self, items: &[NeedItem], picked: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut list = v_flex().id("mmwm-need-list").w(LIST_WIDTH).h_full().flex_none().overflow_y_scroll().border_r_1().border_color(look::hairline(cx));
        let mut last_group = None;
        for (index, item) in items.iter().enumerate() {
            let group = item.group();
            if last_group != Some(group) {
                let count = items.iter().filter(|item| item.group() == group).count();
                list = list.child(
                    h_flex().h(look::NAV_ROW_HEIGHT).flex_none().px(px(16.)).items_center().justify_between().child(look::small(group.title(), cx)).child(look::number(count.to_string(), look::muted(cx), cx)),
                );
                last_group = Some(group);
            }
            list = list.child(self.render_need_row(index, item, index == picked, cx));
        }
        list
    }

    fn render_need_row(&self, index: usize, item: &NeedItem, picked: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let key = item.key();
        let hover = look::hover_fill(cx);
        let first_line = h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(div().flex_1().min_w_0().truncate().child(item.title.clone()))
            .child(look::number(item.age.clone(), look::muted(cx), cx));
        let second_line = h_flex()
            .w_full()
            .gap(px(6.))
            .items_center()
            .child(provider_logo(&item.provider, px(12.), cx))
            .child(look::small(item.project.clone(), cx).flex_none())
            .child(look::small(item.line(), cx).flex_1().min_w_0().truncate());
        h_flex()
            .id(("mmwm-need", index))
            .flex_none()
            .mx(px(8.))
            .px(px(8.))
            .py(px(6.))
            .gap(px(8.))
            .items_start()
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .when(picked, |row| row.bg(look::selected_fill(cx)))
            .when(!picked, move |row| row.hover(move |style| style.bg(hover)))
            .child(div().pt(px(2.)).child(status_ring(group_phase(item.group()), 0, cx)))
            .child(v_flex().flex_1().min_w_0().gap(px(2.)).child(first_line).child(second_line))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::Select);
                this.focus_handle.focus(window, cx);
                this.pick_need(key.clone(), window, cx);
            }))
    }
}
