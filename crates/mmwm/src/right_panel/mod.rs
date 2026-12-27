//! The panel beside a chat: the plan, what changed, the workers, the pull request and the branch. Each section is
//! a card, and a section with nothing in it is left out.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::shown::{ChangeRow, PrFacts, WorkerRow};
use crate::data::thread_status::RowPhase;
use crate::kit::{Sound, drive_mark, outline_button, play, plural, provider_logo, status_ring};
use crate::look;
use crate::window::nav::Page;

const FILES_SHOWN: usize = 12;

fn section(cx: &App) -> Div {
    look::card(cx).flex().flex_col().flex_none().mx(px(8.)).mt(px(8.)).p(px(12.)).gap(px(8.))
}

fn section_head(title: impl Into<SharedString>, right: impl IntoElement) -> Div {
    h_flex().items_center().justify_between().child(div().font_weight(FontWeight::MEDIUM).child(title.into())).child(right)
}

fn plan_row(step: &str, status: &str, cx: &App) -> Div {
    let (icon, color) = match status {
        "completed" => ("check-circle", look::green(cx)),
        "in_progress" => ("circle-half", look::ink(cx)),
        _ => ("circle", look::muted(cx)),
    };
    let text = div().flex_1().min_w_0().when(status == "completed", |text| text.text_color(look::muted(cx))).child(step.to_string());
    h_flex().gap(px(10.)).items_start().child(div().pt(px(2.)).child(ui::mirai_icon(icon).text_color(color))).child(text)
}

/// "2 failed", "1 running", "5 passed": the parts that are not zero.
fn check_counts(pr: &PrFacts) -> Vec<(String, RowPhase)> {
    [(pr.failed, "failed", RowPhase::Failed), (pr.pending, "running", RowPhase::Working), (pr.passed, "passed", RowPhase::Review)]
        .into_iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, word, phase)| (format!("{count} {word}"), phase))
        .collect()
}

impl MmwmWindow {
    pub(crate) fn render_right_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(thread_id) = self.page().thread_id().map(String::from) else { return div().into_any_element() };
        v_flex()
            .id("mmwm-panel")
            .size_full()
            .overflow_y_scroll()
            .pb(px(8.))
            .children(self.plan_section(cx))
            .child(self.changes_section(&thread_id, cx))
            .children(self.workers_section(cx))
            .children(self.pull_request_section(&thread_id, cx))
            .children(self.branch_section(cx))
            .into_any_element()
    }

    fn plan_section(&self, cx: &App) -> Option<Div> {
        let plan = &self.shown.panel.plan;
        if plan.is_empty() {
            return None;
        }
        let done = plan.iter().filter(|(_, status)| status == "completed").count();
        let count = look::number(format!("{done} of {}", plan.len()), look::muted(cx), cx);
        Some(section(cx).child(section_head("Plan", count)).children(plan.iter().map(|(step, status)| plan_row(step, status, cx))))
    }

    fn changes_section(&self, thread_id: &str, cx: &mut Context<Self>) -> Div {
        let panel = &self.shown.panel;
        if panel.changes.is_empty() {
            return section(cx).child(section_head("Changes", div())).child(look::small("No files changed yet.", cx));
        }
        let rows: Vec<AnyElement> = panel.changes.iter().take(FILES_SHOWN).enumerate().map(|(index, change)| self.change_row(thread_id, index, change, cx)).collect();
        let more = panel.changes.len().saturating_sub(FILES_SHOWN);
        let more = (more > 0).then(|| look::number(format!("{more} more"), look::muted(cx), cx));
        let review = outline_button("mmwm-panel-review", "Review", cx).child(look::number("Ctrl R", look::muted(cx), cx)).on_click(cx.listener(|this, _, window, cx| this.toggle_review(window, cx)));
        section(cx).child(section_head("Changes", look::plus_minus(panel.added, panel.removed, cx))).child(v_flex().children(rows)).children(more).child(h_flex().child(review))
    }

    fn change_row(&self, thread_id: &str, index: usize, change: &ChangeRow, cx: &mut Context<Self>) -> AnyElement {
        let (thread_id, path) = (thread_id.to_string(), change.path.clone());
        let hover = look::hover_fill(cx);
        h_flex()
            .id(("mmwm-panel-file", index))
            .h(look::ROW_HEIGHT)
            .mx(px(-6.))
            .px(px(6.))
            .gap(px(8.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(look::code(change.file_name.clone(), look::ink(cx), cx).flex_1().min_w_0().truncate())
            .child(look::plus_minus(change.added, change.removed, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::Select);
                this.review.picked = Some(path.clone());
                this.go_to(Page::Review(thread_id.clone()), window, cx);
            }))
            .into_any_element()
    }

    fn workers_section(&self, cx: &mut Context<Self>) -> Option<Div> {
        let workers = &self.shown.panel.workers;
        if workers.is_empty() {
            return None;
        }
        let rows: Vec<AnyElement> = workers.iter().map(|worker| self.worker_row(worker, cx)).collect();
        Some(section(cx).child(section_head("Workers", look::number(workers.len().to_string(), look::muted(cx), cx))).child(v_flex().children(rows)))
    }

    fn worker_row(&self, worker: &WorkerRow, cx: &mut Context<Self>) -> AnyElement {
        let thread_id = worker.thread_id.clone();
        let hover = look::hover_fill(cx);
        let state = match worker.phase {
            RowPhase::Working => drive_mark(0, cx).into_any_element(),
            RowPhase::Done | RowPhase::New => look::number("done", look::green(cx), cx).into_any_element(),
            phase => status_ring(phase, 0, cx).into_any_element(),
        };
        h_flex()
            .id(SharedString::from(format!("mmwm-worker-{thread_id}")))
            .h(px(44.))
            .mx(px(-6.))
            .px(px(6.))
            .gap(px(8.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(provider_logo(&worker.provider, px(16.), cx))
            .child(v_flex().flex_1().min_w_0().child(div().truncate().child(worker.name.clone())).child(look::small(worker.agent.clone(), cx).truncate()))
            .child(state)
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::ThreadSelect);
                this.open_thread(thread_id.clone(), window, cx);
            }))
            .into_any_element()
    }

    fn pull_request_section(&self, thread_id: &str, cx: &mut Context<Self>) -> Option<Div> {
        let pr = self.shown.panel.pr.as_ref()?;
        let thread_id = thread_id.to_string();
        let counts = check_counts(pr);
        let quiet = counts.is_empty().then(|| look::small("No checks yet.", cx));
        let counts = h_flex().gap(px(12.)).children(counts.into_iter().map(|(text, phase)| look::number(text, look::phase_color(phase, cx), cx)));
        let feedback = outline_button("mmwm-panel-feedback", "See feedback", cx).on_click(cx.listener(move |this, _, window, cx| {
            play(Sound::Select);
            this.go_to(Page::PullRequest(thread_id.clone()), window, cx);
        }));
        Some(section(cx).child(section_head("Pull request", look::number(pr.number.to_string(), look::muted(cx), cx))).child(counts).children(quiet).child(h_flex().child(feedback)))
    }

    fn branch_section(&self, cx: &App) -> Option<Div> {
        let branch = self.branches.of(&self.current_folder())?;
        let files = self.shown.panel.changes.len();
        let row = h_flex()
            .gap(px(8.))
            .items_center()
            .child(ui::mirai_icon("branch").text_color(look::muted(cx)))
            .child(look::code(branch, look::ink(cx), cx).flex_1().min_w_0().truncate())
            .children((files > 0).then(|| look::number(plural(files, "file"), look::muted(cx), cx)));
        Some(section(cx).child(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn only_checks_that_exist_are_counted() {
        let pr = PrFacts { number: 42, url: String::new(), failed: 2, passed: 5, pending: 0 };
        let words: Vec<String> = check_counts(&pr).into_iter().map(|(text, _)| text).collect();
        assert_eq!(words, ["2 failed", "5 passed"]);
    }
}
