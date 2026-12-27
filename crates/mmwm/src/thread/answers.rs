//! The numbered answers to a question, the same in the chat and on Needs you, and what a picked one does.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::needs_you::{AnswerChoice, AnswerOption, answers_of, asks_now};
use crate::data::projects::project_name;
use crate::kit::{Sound, play};
use crate::look;

impl MmwmWindow {
    pub(crate) fn give_answer(&self, thread_id: &str, choice: AnswerChoice) {
        play(Sound::Confirm);
        let thread_id = thread_id.to_string();
        self.hub.send(match choice {
            AnswerChoice::Option { request_id, option_id } => HubCall::PermissionAnswer { thread_id, request_id, option_id: Some(option_id) },
            AnswerChoice::AlwaysAllow { rule } => HubCall::AllowCommand { thread_id, command: rule },
            AnswerChoice::ApprovePlan => HubCall::RoadmapApprove { thread_id },
        });
    }

    /// Answers the thread's open question with its option at `index`; false when there is none.
    pub(crate) fn answer_question(&mut self, thread_id: &str, index: usize, _: &mut Context<Self>) -> bool {
        let choice = {
            let hub = self.hub.read();
            let asks = hub.thread(thread_id).and_then(|thread| asks_now(thread, &project_name(&hub, &thread.cwd)));
            asks.and_then(|asks| answers_of(&asks).into_iter().nth(index))
        };
        let Some(answer) = choice else { return false };
        self.give_answer(thread_id, answer.choice);
        true
    }

    /// One 44 px row per answer: the label, what it means, its number.
    pub(crate) fn render_answers(&self, thread_id: &str, answers: Vec<AnswerOption>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hover = look::hover_fill(cx);
        let rows: Vec<Stateful<Div>> = answers
            .into_iter()
            .enumerate()
            .map(|(index, answer)| {
                let (thread_id, choice) = (thread_id.to_string(), answer.choice);
                h_flex()
                    .id(SharedString::from(format!("mmwm-answer-{thread_id}-{index}")))
                    .h(px(44.))
                    .px(px(12.))
                    .gap(px(12.))
                    .items_center()
                    .cursor_pointer()
                    .when(index > 0, |row| row.border_t_1().border_color(look::hairline(cx)))
                    .hover(move |style| style.bg(hover))
                    .child(div().flex_none().max_w(relative(0.6)).truncate().font_weight(FontWeight::MEDIUM).child(answer.label))
                    .child(look::small(answer.note, cx).flex_1().min_w_0().truncate())
                    .child(look::number((index + 1).to_string(), look::muted(cx), cx))
                    .on_click(cx.listener(move |this, _, _, _| this.give_answer(&thread_id, choice.clone())))
            })
            .collect();
        look::card(cx).w_full().flex().flex_col().overflow_hidden().children(rows)
    }

    /// The command the agent wants to run, in a strip of its own.
    pub(crate) fn render_command(&self, command: String, folder: String, cx: &App) -> impl IntoElement + use<> {
        h_flex()
            .w_full()
            .min_h(px(40.))
            .px(px(12.))
            .py(px(8.))
            .gap(px(10.))
            .items_center()
            .bg(look::soft_fill(cx))
            .rounded(ui::kit::tokens::radius_xl())
            .child(ui::mirai_icon("terminal").text_color(look::muted(cx)))
            .child(look::code(command, look::ink(cx), cx).flex_1().min_w_0())
            .child(look::number(folder, look::muted(cx), cx))
    }
}
