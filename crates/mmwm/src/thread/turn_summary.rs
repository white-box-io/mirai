//! Above the last row: the agent's step list as a checklist ("2/6 steps"), and once a turn ends the files it
//! changed ("4 files changed +120 −8") with a Review button that opens the Review tab.

use agent::thread::Thread;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::timeline::is_running;
use crate::MmwmWindow;
use crate::look;
use crate::window::RightTab;

pub struct TurnSummary {
    /// (step, status pending|in_progress|completed).
    pub plan: Vec<(String, String)>,
    /// (files, added, removed), shown once no turn runs.
    pub changed: Option<(usize, usize, usize)>,
}

pub fn turn_summary_of(thread: &Thread) -> TurnSummary {
    let changed = (!is_running(thread) && !thread.changes.is_empty())
        .then(|| (thread.changes.len(), thread.changes.iter().map(|change| change.added).sum(), thread.changes.iter().map(|change| change.removed).sum()));
    TurnSummary { plan: thread.plan.clone(), changed }
}

/// "2/6 steps".
pub fn done_count(plan: &[(String, String)]) -> String {
    format!("{}/{} steps", plan.iter().filter(|(_, status)| status == "completed").count(), plan.len())
}

impl MmwmWindow {
    pub(super) fn render_turn_summary(&self, summary: TurnSummary, cx: &mut Context<Self>) -> AnyElement {
        let plan = (!summary.plan.is_empty()).then(|| {
            let rows = summary.plan.iter().map(|(step, status)| {
                let (icon, color) = match status.as_str() {
                    "completed" => ("check-circle", look::green(cx)),
                    "in_progress" => ("circle-half", look::ink(cx)),
                    _ => ("circle", look::faint(cx)),
                };
                h_flex()
                    .gap(px(8.))
                    .py(px(3.))
                    .items_center()
                    .text_size(px(12.5))
                    .child(ui::mirai_icon(icon).size(px(13.)).text_color(color))
                    .child(div().min_w_0().truncate().when(status == "completed", |text| text.text_color(look::muted(cx))).child(step.clone()))
            });
            v_flex()
                .mb(px(10.))
                .px(px(12.))
                .py(px(8.))
                .border_1()
                .border_color(look::box_edge(cx))
                .child(h_flex().pb(px(4.)).justify_between().child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).child("Steps")).child(look::mono_text(done_count(&summary.plan), 11., look::muted(cx), cx)))
                .children(rows)
        });
        let changed = summary.changed.map(|(files, added, removed)| {
            let noun = if files == 1 { "file" } else { "files" };
            h_flex()
                .mb(px(10.))
                .pl(px(12.))
                .pr(px(6.))
                .py(px(6.))
                .gap(px(10.))
                .items_center()
                .border_1()
                .border_color(look::box_edge(cx))
                .child(ui::mirai_icon("diff").size(px(13.)).text_color(look::muted(cx)))
                .child(div().flex_1().text_size(px(12.5)).child(format!("{files} {noun} changed")))
                .child(look::mono_text(format!("+{added}"), 11.5, look::green(cx), cx))
                .child(look::mono_text(format!("−{removed}"), 11.5, look::red(cx), cx))
                .child(look::outline_button("mmwm-open-review", "Review", cx).on_click(cx.listener(|this, _, _, cx| {
                    this.show_right_panel = true;
                    this.right_tab = RightTab::Review;
                    cx.notify();
                })))
        });
        v_flex().children(plan).children(changed).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn counts_finished_steps() {
        let plan = vec![("a".to_string(), "completed".to_string()), ("b".to_string(), "in_progress".to_string()), ("c".to_string(), "pending".to_string())];
        assert_eq!(done_count(&plan), "1/3 steps");
    }
}
