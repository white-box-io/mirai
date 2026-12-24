//! Review's foot: the commit message with the branch, then what comes next. One ink button at a time: Commit while
//! something is not committed, else Merge for a worktree, else Approve.

use git_panel::thread_ship::RepoFacts;
use gpui_kit::component::h_flex;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use hub::HubCall;

use super::ReviewData;
use super::ship::{can_open_pr, uncommitted_paths};
use crate::MmwmWindow;
use crate::kit::{Sound, ink_button, outline_button, play, plural};
use crate::look;
use crate::window::nav::Page;

/// Said to the agent when you send work back without a note.
const DEFAULT_FIX_NOTE: &str = "Please check your changes again and fix what is wrong before I approve them.";

/// The main action of the foot.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MainStep {
    Commit,
    Merge,
    Approve,
    Nothing,
}

fn main_step(to_commit: usize, is_worktree: bool, waits: bool) -> MainStep {
    match (to_commit > 0, is_worktree, waits) {
        (true, _, _) => MainStep::Commit,
        (false, true, _) => MainStep::Merge,
        (false, false, true) => MainStep::Approve,
        _ => MainStep::Nothing,
    }
}

impl MmwmWindow {
    pub(super) fn render_review_foot(&self, data: &ReviewData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let facts = self.review.facts(&data.folder).cloned().unwrap_or_default();
        let to_commit = if facts.is_repo { uncommitted_paths(&data.files, &facts) } else { Vec::new() };
        let step = if data.files.is_empty() { MainStep::Nothing } else { main_step(to_commit.len(), facts.main_folder.is_some(), data.waits) };
        let mut buttons: Vec<Stateful<Div>> = Vec::new();
        buttons.extend(self.worktree_remove_button(data, &facts, &to_commit, cx));
        buttons.extend(self.send_back_button(data, cx));
        buttons.extend(self.pull_request_button(data, &facts, &to_commit, cx));
        if data.waits && step != MainStep::Approve {
            buttons.push(self.approve_button(data, false, cx));
        }
        let main = match step {
            MainStep::Commit => Some(self.commit_button(data, to_commit, cx)),
            MainStep::Merge => Some(self.merge_button(data, &facts, cx)),
            MainStep::Approve => Some(self.approve_button(data, true, cx)),
            MainStep::Nothing => None,
        };
        let left = self.foot_left(step, &facts, cx);
        h_flex().min_h(px(64.)).flex_none().px(px(20.)).gap(px(8.)).items_center().border_t_1().border_color(look::hairline(cx)).child(left).children(buttons).children(main)
    }

    /// The last step's result, else the commit message, else the branch alone.
    fn foot_left(&self, step: MainStep, facts: &RepoFacts, cx: &mut Context<Self>) -> Div {
        let branch = look::number(facts.branch.clone(), look::muted(cx), cx);
        let row = h_flex().flex_1().min_w_0().gap(px(10.)).items_center();
        if let Some(busy) = self.review.busy {
            return row.child(look::small(busy, cx)).child(branch);
        }
        if let Some(result) = &self.review.result {
            let (text, color) = match result {
                Ok(text) => (text.clone(), look::muted(cx)),
                Err(text) => (text.clone(), look::red(cx)),
            };
            return row.child(div().flex_1().min_w_0().py(px(8.)).text_size(look::TEXT_SMALL).text_color(color).child(text));
        }
        let icon = |name: &'static str| ui::mirai_icon(name).size(px(14.)).text_color(look::muted(cx));
        match step {
            MainStep::Commit => row.child(icon("commit")).child(div().flex_1().min_w_0().child(Input::new(&self.review.commit_message).appearance(false))).child(branch),
            _ if facts.is_repo => row.child(icon("branch")).child(branch),
            _ => row,
        }
    }

    fn commit_button(&self, data: &ReviewData, paths: Vec<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        let (folder, title) = (data.folder.clone(), data.title.clone());
        ink_button("mmwm-review-commit", format!("Commit {}", plural(paths.len(), "file")), cx)
            .on_click(cx.listener(move |this, _, _, cx| this.commit_thread(folder.clone(), title.clone(), paths.clone(), cx)))
    }

    fn merge_button(&self, data: &ReviewData, facts: &RepoFacts, cx: &mut Context<Self>) -> Stateful<Div> {
        let (title, facts) = (data.title.clone(), facts.clone());
        ink_button("mmwm-review-merge", format!("Merge into {}", facts.main_branch), cx).on_click(cx.listener(move |this, _, _, cx| this.merge_worktree(&facts, title.clone(), cx)))
    }

    fn approve_button(&self, data: &ReviewData, is_main: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let thread_id = data.thread_id.clone();
        let button = if is_main { ink_button("mmwm-review-approve", "Approve", cx) } else { outline_button("mmwm-review-approve", "Approve", cx) };
        button.on_click(cx.listener(move |this, _, _, cx| {
            play(Sound::Confirm);
            this.hub_then_redraw(HubCall::ReviewSeen { thread_id: thread_id.clone(), reader_thread: None }, cx);
        }))
    }

    /// Your line notes go back to the agent; without notes, work that waits for review can still go back.
    fn send_back_button(&self, data: &ReviewData, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let thread_id = data.thread_id.clone();
        let notes = data.notes.len();
        if notes > 0 {
            let button = outline_button("mmwm-review-send-notes", format!("Send {} back", plural(notes, "note")), cx).on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::Sent);
                this.hub.send(HubCall::ThreadSendReview { thread_id: thread_id.clone() });
                this.open_thread(thread_id.clone(), window, cx);
            }));
            return Some(button);
        }
        (data.waits && !data.running).then(|| outline_button("mmwm-review-send-back", "Send back", cx).on_click(cx.listener(move |this, _, _, _| this.send_back(thread_id.clone(), String::new()))))
    }

    fn pull_request_button(&self, data: &ReviewData, facts: &RepoFacts, to_commit: &[String], cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if let Some(pr) = &data.pr {
            let thread_id = data.thread_id.clone();
            return Some(outline_button("mmwm-review-see-pr", format!("Pull request {}", pr.number), cx).on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::Select);
                this.go_to(Page::PullRequest(thread_id.clone()), window, cx);
            })));
        }
        if !can_open_pr(facts) || !to_commit.is_empty() || data.files.is_empty() {
            return None;
        }
        let (thread_id, facts) = (data.thread_id.clone(), facts.clone());
        Some(outline_button("mmwm-review-pr", "Open a PR", cx).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(data) = this.review_data(&thread_id) {
                this.open_pr(&data, &facts, cx);
            }
        })))
    }

    fn worktree_remove_button(&self, data: &ReviewData, facts: &RepoFacts, to_commit: &[String], cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if facts.main_folder.is_none() || !to_commit.is_empty() || data.running {
            return None;
        }
        let (thread_id, folder, facts) = (data.thread_id.clone(), data.folder.clone(), facts.clone());
        Some(outline_button("mmwm-review-remove-worktree", "Remove worktree", cx).on_click(cx.listener(move |this, _, _, cx| this.remove_worktree(thread_id.clone(), folder.clone(), &facts, cx))))
    }

    /// The note (or a plain default) goes back to the agent, which works on it again.
    pub(crate) fn send_back(&mut self, thread_id: String, note: String) {
        play(Sound::Sent);
        let note = if note.trim().is_empty() { DEFAULT_FIX_NOTE.to_string() } else { note };
        self.hub.send(HubCall::ReviewFix { thread_id, note, caller_thread: None });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn there_is_one_main_step_at_a_time() {
        assert_eq!(main_step(3, true, true), MainStep::Commit);
        assert_eq!(main_step(0, true, true), MainStep::Merge);
        assert_eq!(main_step(0, false, true), MainStep::Approve);
        assert_eq!(main_step(0, false, false), MainStep::Nothing);
    }
}
