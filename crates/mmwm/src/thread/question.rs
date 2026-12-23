//! The timeline's last row: the question that waits on you (with its answer buttons), a plan waiting for
//! approval, or the working line while a turn runs.

use agent::thread::{Thread, ThreadState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::needs_you::AnswerOption;
use crate::data::thread_status::plan_waits;
use crate::look;

pub enum Trailing {
    Question { request_id: u64, text: String, options: Vec<AnswerOption> },
    Plan { steps: usize },
    Working { seconds: u64 },
    Nothing,
}

pub fn trailing_of(thread: &Thread) -> Trailing {
    if let Some(request) = &thread.pending_permission {
        let text = request.description.clone().filter(|text| !text.trim().is_empty()).unwrap_or_else(|| request.title.clone());
        let options = request
            .options
            .iter()
            .map(|option| AnswerOption { id: option.option_id.clone(), label: option.name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| option.option_id.clone()) })
            .collect();
        return Trailing::Question { request_id: request.request_id, text, options };
    }
    if plan_waits(thread) {
        return Trailing::Plan { steps: thread.plan_mode.as_ref().map(|plan| plan.steps.len()).unwrap_or(0) };
    }
    if thread.state == ThreadState::Running {
        return Trailing::Working { seconds: thread.turn_started.map(|started| started.elapsed().as_secs()).unwrap_or(0) };
    }
    Trailing::Nothing
}

/// "needs you" in amber mono, then the question in semibold.
pub fn needs_you_head(text: &str, cx: &App) -> Div {
    h_flex().gap(px(8.)).items_baseline().child(look::mono_text("needs you", 11., look::amber(cx), cx).flex_none()).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(text.to_string()))
}

/// A question that waits on you: a box with an amber edge on its left.
fn waiting_box(content: impl IntoElement, cx: &App) -> Div {
    div()
        .relative()
        .mb(px(12.))
        .pl(px(14.))
        .pr(px(10.))
        .py(px(10.))
        .border_1()
        .border_color(look::box_edge(cx))
        .child(div().absolute().top_0().bottom_0().left_0().w(px(2.)).bg(look::amber(cx)))
        .child(content)
}

impl MmwmWindow {
    pub(super) fn render_trailing(&self, thread_id: &str, trailing: Trailing, cx: &mut Context<Self>) -> AnyElement {
        match trailing {
            Trailing::Question { request_id, text, options } => {
                let buttons = options.iter().enumerate().map(|(index, option)| {
                    let (hub, thread_id, option_id) = (self.hub.clone(), thread_id.to_string(), option.id.clone());
                    look::outline_button(SharedString::from(format!("mmwm-answer-{index}")), option.label.clone(), cx)
                        .when(index == 0, |button| button.child(look::mono_text("recommended", 10., look::faint(cx), cx)))
                        .on_click(move |_, _, _| hub.send(HubCall::PermissionAnswer { thread_id: thread_id.clone(), request_id, option_id: Some(option_id.clone()) }))
                });
                waiting_box(v_flex().gap(px(8.)).child(needs_you_head(&text, cx)).child(h_flex().flex_wrap().gap(px(6.)).children(buttons)), cx).into_any_element()
            }
            Trailing::Plan { steps } => {
                let (hub, thread_id) = (self.hub.clone(), thread_id.to_string());
                let approve = look::outline_button("mmwm-approve-plan", "Approve plan", cx).on_click(move |_, _, _| hub.send(HubCall::RoadmapApprove { thread_id: thread_id.clone() }));
                let question = format!("Approve the plan ({steps} steps)? Or type a change below.");
                waiting_box(v_flex().gap(px(8.)).child(needs_you_head(&question, cx)).child(h_flex().child(approve)), cx).into_any_element()
            }
            Trailing::Working { seconds } => div().pb(px(12.)).child(ui::working_line(seconds, cx)).into_any_element(),
            Trailing::Nothing => div().h(px(24.)).into_any_element(),
        }
    }
}
