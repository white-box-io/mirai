//! Needs you: every question and every review waiting, across all projects, as cards you answer in place.
//! A question gets its answer buttons; a review gets Approve, Send back and Open review.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::needs_you::{NeedItem, NeedKind, summary_line};
use crate::look;
use crate::window::RightTab;
use crate::window::nav::Page;

const PAGE_WIDTH: Pixels = px(560.);

impl MmwmWindow {
    pub(crate) fn render_needs_you(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let items = self.snapshot.needs_you.clone();
        let heading = div().flex().flex_wrap().text_size(px(22.)).child(div().text_color(look::muted(cx)).child("Needs you.")).child(div().child(format!("\u{a0}{}", summary_line(&items))));
        let cards: Vec<AnyElement> = items.iter().enumerate().map(|(index, item)| self.render_need_card(index, item, cx)).collect();
        div().id("mmwm-needs-you").size_full().overflow_y_scroll().child(h_flex().w_full().justify_center().px(px(24.)).pt(px(48.)).pb(px(24.)).child(v_flex().w_full().max_w(PAGE_WIDTH).gap(px(12.)).child(heading.mb(px(8.))).children(cards)))
    }

    fn render_need_card(&self, index: usize, item: &NeedItem, cx: &mut Context<Self>) -> AnyElement {
        let open_id = item.thread_id.clone();
        let head = h_flex()
            .id(("mmwm-need-head", index))
            .gap(px(8.))
            .items_center()
            .cursor_pointer()
            .child(look::plain_dot(if item.is_question() { look::amber(cx) } else { look::green(cx) }))
            .child(div().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).child(item.title.clone()))
            .child(look::mono_text(item.project.clone(), 11., look::muted(cx), cx))
            .child(div().flex_1())
            .child(look::mono_text(format!("{} {}", item.agent, item.age), 11., look::muted(cx), cx))
            .on_click(cx.listener(move |this, _, window, cx| this.open_thread(open_id.clone(), window, cx)));
        let body = match &item.kind {
            NeedKind::Question { request_id, text, options } => self.question_body(index, &item.thread_id, *request_id, text, options, cx).into_any_element(),
            NeedKind::Plan { steps } => self.plan_body(index, &item.thread_id, *steps, cx).into_any_element(),
            NeedKind::Review { files, added, removed } => self.review_body(index, &item.thread_id, *files, *added, *removed, cx).into_any_element(),
        };
        v_flex().px(px(16.)).py(px(14.)).gap(px(10.)).bg(look::card_bg(cx)).border_1().border_color(look::hairline(cx)).child(head).child(body).into_any_element()
    }

    fn question_body(&self, index: usize, thread_id: &str, request_id: u64, text: &str, options: &[crate::data::needs_you::AnswerOption], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let buttons = options.iter().enumerate().map(|(position, option)| {
            let (hub, thread_id, option_id) = (self.hub.clone(), thread_id.to_string(), option.id.clone());
            let id = SharedString::from(format!("mmwm-need-{index}-answer-{position}"));
            let button = if position == 0 { look::ink_button(id, option.label.clone(), cx) } else { look::outline_button(id, option.label.clone(), cx) };
            button.on_click(move |_, _, _| hub.send(HubCall::PermissionAnswer { thread_id: thread_id.clone(), request_id, option_id: Some(option_id.clone()) })).into_any_element()
        });
        let type_id = thread_id.to_string();
        let type_answer = div()
            .id(("mmwm-need-type", index))
            .cursor_pointer()
            .child(look::mono_text("or type an answer", 11., look::faint(cx), cx))
            .on_click(cx.listener(move |this, _, window, cx| this.type_answer(type_id.clone(), window, cx)));
        v_flex().gap(px(10.)).child(div().text_size(px(13.)).child(text.to_string())).child(h_flex().flex_wrap().gap(px(8.)).items_center().children(buttons).child(type_answer))
    }

    fn plan_body(&self, index: usize, thread_id: &str, steps: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (hub, approve_id, type_id) = (self.hub.clone(), thread_id.to_string(), thread_id.to_string());
        let approve = look::ink_button(("mmwm-need-plan", index), "Approve plan", cx).on_click(move |_, _, _| hub.send(HubCall::RoadmapApprove { thread_id: approve_id.clone() }));
        let change = look::outline_button(("mmwm-need-plan-change", index), "Change it", cx).on_click(cx.listener(move |this, _, window, cx| this.type_answer(type_id.clone(), window, cx)));
        v_flex().gap(px(10.)).child(div().text_size(px(13.)).child(format!("A plan of {steps} steps waits for your approval."))).child(h_flex().gap(px(8.)).child(approve).child(change))
    }

    fn review_body(&self, index: usize, thread_id: &str, files: usize, added: usize, removed: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (hub, approve_id, back_id, open_id) = (self.hub.clone(), thread_id.to_string(), thread_id.to_string(), thread_id.to_string());
        let line = h_flex()
            .gap(px(8.))
            .items_center()
            .child(look::mono_text("review ready", 11., look::green(cx), cx))
            .child(look::mono_text(format!("{files} files"), 11., look::muted(cx), cx))
            .child(look::mono_text(format!("+{added} −{removed}"), 11., look::muted(cx), cx));
        let approve = look::ink_button(("mmwm-need-approve", index), "Approve", cx).on_click(move |_, _, _| hub.send(HubCall::ReviewSeen { thread_id: approve_id.clone(), reader_thread: None }));
        let send_back = look::outline_button(("mmwm-need-back", index), "Send back", cx).on_click(cx.listener(move |this, _, window, cx| this.send_back(back_id.clone(), window, cx)));
        let open = look::outline_button(("mmwm-need-open", index), "Open review", cx).on_click(cx.listener(move |this, _, window, cx| {
            this.right_tab = RightTab::Review;
            this.show_right_panel = true;
            this.go_to(Page::Thread(open_id.clone()), window, cx);
        }));
        v_flex().gap(px(10.)).child(line).child(h_flex().gap(px(8.)).child(approve).child(send_back).child(open))
    }
}
