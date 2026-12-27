//! Review: the thread's changed files on the left, the picked file's changes on the right, block by block. Undo a
//! block, leave notes on lines and send them back, then commit only this thread's files and open a pull request.

mod actions;
mod blocks;
mod diff_lines;
mod diff_view;
mod file_list;
mod foot;
mod ship;
mod state;

pub(crate) use state::ReviewState;

use agent::review_notes::ReviewNote;
use agent::thread::{ChatItem, PrLink, Review, Thread};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::projects::{account_name, thread_title};
use crate::data::shown::ChangeRow;
use crate::kit::{ghost_button, outline_button, plural, state_note};
use crate::look;
use state::DiffKey;

/// The thread's side of the page, copied out of the hub.
struct ReviewData {
    thread_id: String,
    title: String,
    folder: String,
    agent: String,
    /// The thread's own files: what commit and merge work on.
    files: Vec<ChangeRow>,
    /// The files the list shows: the thread's, or the whole branch's.
    shown: Vec<ChangeRow>,
    /// Whole branch: the base the files are compared with; None while the branch is read or in thread scope.
    base: Option<String>,
    notes: Vec<ReviewNote>,
    pr: Option<PrLink>,
    waits: bool,
    running: bool,
    last_answer: String,
    /// The last run of the project's checks: (what passed or failed, what was skipped).
    checks: Option<ChatItem>,
}

fn same_file(left: &str, right: &str) -> bool {
    let (left, right) = (left.replace('\\', "/"), right.replace('\\', "/"));
    left == right || left.ends_with(&format!("/{right}")) || right.ends_with(&format!("/{left}"))
}

fn last_answer(thread: &Thread) -> String {
    let answer = thread.items.iter().rev().find_map(|item| match item {
        ChatItem::Agent(text) => Some(text.clone()),
        _ => None,
    });
    answer.unwrap_or_default()
}

/// The head of a page that belongs to a thread: the heading, what goes on the right, and the way back.
pub(crate) fn page_header(heading: Div, right: impl IntoElement, back: Stateful<Div>, cx: &App) -> Div {
    h_flex()
        .h(look::PAGE_HEADER_HEIGHT)
        .flex_none()
        .px(px(12.))
        .gap(px(12.))
        .items_center()
        .border_b_1()
        .border_color(look::hairline(cx))
        .child(div().flex_1().min_w_0().child(heading))
        .child(right)
        .child(back)
}

impl MmwmWindow {
    fn review_data(&self, thread_id: &str) -> Option<ReviewData> {
        let files = self.shown.panel.changes.clone();
        let hub = self.hub.read();
        let thread = hub.thread(thread_id)?;
        Some(ReviewData {
            thread_id: thread_id.to_string(),
            title: thread_title(thread),
            folder: thread.cwd.clone(),
            agent: account_name(&hub, thread),
            shown: files.clone(),
            base: None,
            files,
            notes: thread.review_notes.clone(),
            pr: thread.pr.clone(),
            waits: thread.review == Review::Waiting,
            running: thread.is_busy(),
            last_answer: last_answer(thread),
            checks: thread.items.iter().rev().find(|item| matches!(item, ChatItem::Checks { .. })).cloned(),
        })
    }

    pub(crate) fn back_to_thread(&self, thread_id: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let thread_id = thread_id.to_string();
        ghost_button("mmwm-back-to-thread", "chevron-left", "Back to the thread", cx).on_click(cx.listener(move |this, _, window, cx| this.open_thread(thread_id.clone(), window, cx)))
    }

    /// The picked file, else the first one; it counts as read.
    fn pick_shown_file(&mut self, data: &ReviewData, cx: &mut Context<Self>) -> Option<ChangeRow> {
        let picked = self.review.picked.as_ref().and_then(|path| data.shown.iter().find(|file| file.path == *path));
        let file = picked.or(data.shown.first())?.clone();
        self.review.read.insert((file.path.clone(), file.added, file.removed));
        if let Some(base) = &data.base {
            // Whole branch: git has both sides, the thread's record of the change is not needed.
            let key = DiffKey { folder: data.folder.clone(), path: file.path.clone(), stamp: (file.added, file.removed, 0, self.review.reloads), base: Some(base.clone()) };
            self.load_diff(key, || Some(agent::changes::FileChange::default()), cx);
            return Some(file);
        }
        let hub = self.hub.clone();
        let (thread_id, path) = (data.thread_id.clone(), file.path.clone());
        let lines = {
            let hub = hub.read();
            hub.thread(&thread_id).and_then(|thread| thread.changes.iter().find(|change| change.path == path)).map_or(0, |change| change.lines.len())
        };
        let key = DiffKey { folder: data.folder.clone(), path: file.path.clone(), stamp: (file.added, file.removed, lines, self.review.reloads), base: None };
        let change = move || hub.read().thread(&thread_id).and_then(|thread| thread.changes.iter().find(|change| change.path == path).cloned());
        self.load_diff(key, change, cx);
        Some(file)
    }

    /// Whole branch: swaps the shown files for the branch's, read in the background.
    fn use_branch_scope(&mut self, data: &mut ReviewData, cx: &mut Context<Self>) {
        let is_repo = self.review.facts(&data.folder).is_some_and(|facts| facts.is_repo);
        if !self.review.whole_branch || !is_repo {
            return;
        }
        self.load_branch(&data.folder, cx);
        match self.review.branch_scope(&data.folder) {
            Some(scope) => {
                data.shown = scope.files.clone();
                data.base = Some(scope.base.clone());
            }
            None => data.shown.clear(),
        }
    }

    pub(crate) fn render_review_page(&mut self, thread_id: &str, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if std::mem::take(&mut self.review.clear_message) {
            self.review.commit_message.update(cx, |input, cx| input.set_value("", window, cx));
        }
        let Some(mut data) = self.review_data(thread_id) else { return div().into_any_element() };
        self.load_facts(&data.folder, cx);
        self.use_branch_scope(&mut data, cx);
        let shown = self.pick_shown_file(&data, cx);
        let (added, removed, rest) = match &data.base {
            Some(base) => {
                let (added, removed) = data.shown.iter().fold((0, 0), |(added, removed), file| (added + file.added, removed + file.removed));
                (added, removed, format!("{} changed on this branch since {base}", plural(data.shown.len(), "file")))
            }
            None => (self.shown.panel.added, self.shown.panel.removed, format!("{} changed by {}", plural(data.files.len(), "file"), data.agent)),
        };
        let header = page_header(look::two_tone("Review.", rest, look::TEXT_READING, cx), look::plus_minus(added, removed, cx), self.back_to_thread(thread_id, cx), cx);
        let (empty_icon, empty) = match (self.review.whole_branch && data.base.is_none() && data.shown.is_empty(), data.base.is_some()) {
            (true, _) => ("loader", "Reading the branch"),
            (false, true) => ("branch", "Nothing changed on this branch yet."),
            (false, false) => ("diff", "No changes to review yet."),
        };
        let body = match shown {
            Some(file) => h_flex().flex_1().min_h_0().w_full().items_stretch().child(self.render_file_list(&data, &file, cx)).child(self.render_diff(&data, &file, cx)).into_any_element(),
            // The list stays, so the scope can be switched back.
            None => {
                let back_to = data.thread_id.clone();
                let back = outline_button("mmwm-review-empty-back", "Back to the thread", cx).on_click(cx.listener(move |this, _, window, cx| this.open_thread(back_to.clone(), window, cx)));
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_stretch()
                    .when(self.review.facts(&data.folder).is_some_and(|facts| facts.is_repo), |body| body.child(self.render_file_list_empty(&data, cx)))
                    .child(state_note(empty_icon, empty, Some(back), cx))
                    .into_any_element()
            }
        };
        let foot = self.render_review_foot(&data, cx);
        v_flex().size_full().child(header).child(body).child(foot).into_any_element()
    }
}
