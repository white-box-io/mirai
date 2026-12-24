//! The question that waits on you, at the end of the chat: a permission prompt with its command, or a plan.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::needs_you::{NeedKind, answers_of};
use crate::data::thread_status::RowPhase;
use crate::kit::{plural, status_ring};
use crate::look;

/// "3m" reads as a time only once it is more than a moment.
fn waiting_label(waiting_for: &str) -> String {
    if waiting_for == "now" { "just now".into() } else { format!("waiting {waiting_for}") }
}

impl MmwmWindow {
    pub(super) fn render_question(&self, thread_id: &str, asks: NeedKind, waiting_for: String, cx: &mut Context<Self>) -> AnyElement {
        let answers = answers_of(&asks);
        let (title, detail, command) = match asks {
            NeedKind::Question { title, detail, command, .. } => (title, detail, command),
            NeedKind::Plan { steps } => (format!("Start on this plan? {}", plural(steps.len(), "step")), "Or write what to change.".to_string(), None),
            NeedKind::Review { .. } | NeedKind::Failed { .. } => return div().into_any_element(),
        };
        let head = h_flex()
            .gap(px(10.))
            .items_center()
            .child(status_ring(RowPhase::Question, 0, cx))
            .child(div().flex_1().min_w_0().text_size(look::TEXT_READING).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(look::number(waiting_label(&waiting_for), look::muted(cx), cx));
        let command = command.map(|command| self.render_command(command, self.shown.composer.project.clone(), cx));
        let block = v_flex()
            .w_full()
            .pt(px(12.))
            .gap(px(12.))
            .child(head)
            .when(!detail.trim().is_empty(), |block| block.child(look::small(detail, cx)))
            .children(command)
            .child(self.render_answers(thread_id, answers, cx));
        ui::motion::pop_enter(block, SharedString::from(format!("mmwm-question-{thread_id}")))
    }
}
