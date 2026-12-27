//! The picked item of Needs you: what it is about in large type, its answers or actions, and a field for your words.

use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::needs_you::{NeedItem, NeedKind};
use crate::kit::{Sound, ghost_button, ink_button, outline_button, play, plural, provider_logo};
use crate::look;
use crate::thread::markdown;
use crate::window::nav::Page;

const DETAIL_WIDTH: Pixels = px(640.);

fn question_text(item: &NeedItem) -> String {
    match &item.kind {
        NeedKind::Question { title, .. } => title.clone(),
        NeedKind::Plan { steps } => format!("Start on this plan? {}", plural(steps.len(), "step")),
        NeedKind::Review { files, .. } => format!("{} changed. Good to keep?", plural(*files, "file")),
        NeedKind::Failed { .. } => "The turn stopped with an error.".into(),
    }
}

impl MmwmWindow {
    pub(super) fn render_need_detail(&self, item: &NeedItem, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (open_id, key) = (item.thread_id.clone(), item.key());
        let snooze = ghost_button("mmwm-need-snooze", "clock", "Snooze 1 h", cx).on_click(cx.listener(move |this, _, _, cx| this.snooze(key.clone(), cx)));
        let open = ghost_button("mmwm-need-open", "message", "Open thread", cx).on_click(cx.listener(move |this, _, window, cx| {
            play(Sound::ThreadSelect);
            this.open_thread(open_id.clone(), window, cx);
        }));
        let head = h_flex()
            .gap(px(8.))
            .items_center()
            .child(provider_logo(&item.provider, px(16.), cx))
            .child(look::small(format!("{} in {}", item.agent, item.project), cx).flex_1().min_w_0().truncate())
            .child(snooze)
            .child(open);
        let question = div().text_size(look::TEXT_QUESTION).font_weight(FontWeight::SEMIBOLD).child(question_text(item));
        let body = v_flex().id(SharedString::from(format!("mmwm-need-body-{}", item.key()))).flex_1().min_h_0().overflow_y_scroll().child(
            v_flex()
                .w_full()
                .max_w(DETAIL_WIDTH)
                .gap(px(16.))
                .child(question)
                .children(self.need_facts(item, cx))
                .children(self.need_actions(item, cx)),
        );
        v_flex().flex_1().min_w_0().h_full().p(px(24.)).gap(px(20.)).child(head).child(body).child(self.reply_field(cx))
    }

    /// What to read before you answer.
    fn need_facts(&self, item: &NeedItem, cx: &App) -> Vec<AnyElement> {
        match &item.kind {
            NeedKind::Question { detail, command, .. } => {
                let detail = (!detail.trim().is_empty()).then(|| look::small(detail.clone(), cx).into_any_element());
                let command = command.clone().map(|command| self.render_command(command, item.project.clone(), cx).into_any_element());
                detail.into_iter().chain(command).collect()
            }
            NeedKind::Plan { steps } => steps
                .iter()
                .enumerate()
                .map(|(index, step)| h_flex().gap(px(12.)).items_start().child(look::number((index + 1).to_string(), look::muted(cx), cx).pt(px(3.))).child(div().flex_1().min_w_0().child(step.clone())).into_any_element())
                .collect(),
            NeedKind::Review { added, removed, answer, .. } => {
                let answer = markdown(format!("mmwm-need-answer-{}", item.thread_id), answer, look::TEXT_READING);
                vec![look::plus_minus(*added, *removed, cx).into_any_element(), answer.into_any_element()]
            }
            NeedKind::Failed { error } => vec![look::code(error.clone(), look::red(cx), cx).into_any_element()],
        }
    }

    fn need_actions(&self, item: &NeedItem, cx: &mut Context<Self>) -> Option<AnyElement> {
        match &item.kind {
            NeedKind::Question { .. } | NeedKind::Plan { .. } => Some(self.render_answers(&item.thread_id, item.answers(), cx).into_any_element()),
            NeedKind::Review { .. } => Some(self.review_actions(&item.thread_id, cx).into_any_element()),
            NeedKind::Failed { .. } => None,
        }
    }

    fn review_actions(&self, thread_id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (review_id, approve_id) = (thread_id.to_string(), thread_id.to_string());
        let review = ink_button("mmwm-need-review", "Review changes", cx).on_click(cx.listener(move |this, _, window, cx| {
            play(Sound::Select);
            this.go_to(Page::Review(review_id.clone()), window, cx);
        }));
        let approve = outline_button("mmwm-need-approve", "Approve", cx).on_click(cx.listener(move |this, _, _, _| {
            play(Sound::Confirm);
            this.hub.send(HubCall::ReviewSeen { thread_id: approve_id.clone(), reader_thread: None });
        }));
        h_flex().gap(px(8.)).child(review).child(approve)
    }

    fn reply_field(&self, cx: &App) -> impl IntoElement + use<> {
        h_flex().flex_none().max_w(DETAIL_WIDTH).h(px(40.)).px(px(4.)).items_center().rounded(ui::kit::scale::radius_field()).bg(ui::kit::tokens::field_fill(cx)).border_1().border_color(look::box_edge(cx)).child(Input::new(&self.inbox.reply).appearance(false))
    }
}
