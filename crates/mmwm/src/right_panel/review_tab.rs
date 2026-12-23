//! Review: "N files +a −d" and the branch, the changed files, the picked file's whole diff with line numbers.
//! Click a line number to leave a note on that line; "Send notes" gives them all to the worker. Below: Approve /
//! Send back, then Commit (only this thread's files) and Push + Create PR. Git runs in the background; nothing
//! here reads the disk while drawing.

use std::path::{Path, PathBuf};

use agent::changes::{DiffLineKind, FileChange};
use agent::review_notes::{NoteSide, ReviewNote};
use agent::thread::{ChatItem, PrLink};
use git_panel::thread_ship::{self, RepoFacts};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use super::diff_lines::numbered;
use super::review_state::NoteTarget;
use crate::MmwmWindow;
use crate::data::details::file_name;
use crate::look;

/// Said to the worker when you send work back without a note.
const DEFAULT_FIX_NOTE: &str = "Please check your changes again and fix what is wrong before I approve them.";
const PR_BODY_LIMIT: usize = 3000;

/// The thread's side of the tab, copied out of the hub.
struct ReviewData {
    title: String,
    folder: String,
    changes: Vec<FileChange>,
    notes: Vec<ReviewNote>,
    pr: Option<PrLink>,
    last_answer: String,
}

fn line_fill(kind: DiffLineKind, cx: &App) -> Option<Hsla> {
    match kind {
        DiffLineKind::Added => Some(look::green(cx).opacity(0.09)),
        DiffLineKind::Removed => Some(look::red(cx).opacity(0.08)),
        _ => None,
    }
}

fn same_file(a: &str, b: &str) -> bool {
    let (a, b) = (a.replace('\\', "/"), b.replace('\\', "/"));
    a == b || a.ends_with(&format!("/{b}")) || b.ends_with(&format!("/{a}"))
}

/// The thread's changed files that git still sees as not committed.
pub fn uncommitted_paths(changes: &[FileChange], facts: &RepoFacts) -> Vec<String> {
    changes.iter().filter(|change| facts.uncommitted.iter().any(|path| same_file(path, &change.path))).map(|change| change.path.clone()).collect()
}

/// A pull request makes sense from a branch of its own on a GitHub repo.
pub fn can_open_pr(facts: &RepoFacts) -> bool {
    facts.is_repo && facts.github && !facts.branch.is_empty() && facts.branch != "HEAD" && facts.branch != facts.base
}

fn note_box(note: &ReviewNote, on_remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> Div {
    h_flex()
        .mx(px(6.))
        .my(px(4.))
        .px(px(10.))
        .py(px(6.))
        .gap(px(8.))
        .items_start()
        .bg(look::card_bg(cx))
        .border_1()
        .border_color(look::box_edge(cx))
        .font_family(cx.theme().font_family.clone())
        .text_size(px(12.))
        .child(div().flex_1().min_w_0().text_color(look::ink(cx)).child(note.text.clone()))
        .child(look::icon_button(SharedString::from(format!("mmwm-note-remove-{}", note.id)), "close", 18., cx).on_click(on_remove))
}

impl MmwmWindow {
    fn review_data(&self, thread_id: &str) -> Option<ReviewData> {
        let hub = self.hub.read();
        let thread = hub.thread(thread_id)?;
        let last_answer = thread.items.iter().rev().find_map(|item| match item {
            ChatItem::Agent(text) => Some(text.clone()),
            _ => None,
        });
        Some(ReviewData {
            title: crate::data::projects::thread_title(thread),
            folder: thread.cwd.clone(),
            changes: thread.changes.clone(),
            notes: thread.review_notes.clone(),
            pr: thread.pr.clone(),
            last_answer: last_answer.unwrap_or_default(),
        })
    }

    pub(super) fn render_review_tab(&mut self, thread_id: &str, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Some(data) = self.review_data(thread_id) else { return div().into_any_element() };
        if data.changes.is_empty() {
            self.load_review_facts(&data.folder, None, cx);
            return v_flex().size_full().p(px(12.)).gap(px(10.)).child(div().flex_1().text_size(px(12.5)).text_color(look::muted(cx)).child("No changes to review yet.")).into_any_element();
        }
        let picked = self.review_file.clone().filter(|path| data.changes.iter().any(|change| change.path == *path)).unwrap_or_else(|| data.changes[0].path.clone());
        let shown = data.changes.iter().find(|change| change.path == picked).cloned();
        let file_key = shown.as_ref().map(|change| (PathBuf::from(&data.folder).join(&change.path), change.lines.len()));
        self.load_review_facts(&data.folder, file_key.clone(), cx);
        let facts = self.review.facts(&data.folder).cloned();
        let (added, removed) = (data.changes.iter().map(|change| change.added).sum::<usize>(), data.changes.iter().map(|change| change.removed).sum::<usize>());
        let noun = if data.changes.len() == 1 { "file" } else { "files" };
        let header = h_flex()
            .gap(px(8.))
            .items_center()
            .text_size(px(12.5))
            .child(div().font_weight(FontWeight::MEDIUM).child(format!("{} {noun}", data.changes.len())))
            .child(look::mono_text(format!("+{added}"), 11.5, look::green(cx), cx))
            .child(look::mono_text(format!("−{removed}"), 11.5, look::red(cx), cx))
            .child(div().flex_1())
            .children(facts.as_ref().filter(|facts| !facts.branch.is_empty()).map(|facts| {
                h_flex().gap(px(4.)).items_center().child(ui::mirai_icon("branch").size(px(12.)).text_color(look::muted(cx))).child(look::mono_text(facts.branch.clone(), 11., look::muted(cx), cx).max_w(px(130.)).truncate())
            }));
        let files: Vec<AnyElement> = data
            .changes
            .iter()
            .map(|change| {
                let notes = data.notes.iter().filter(|note| same_file(&note.path, &change.path)).count();
                self.review_file_row(change, change.path == picked, notes, cx).into_any_element()
            })
            .collect();
        let file_text = file_key.as_ref().and_then(|key| self.review.file_text(key)).map(str::to_string);
        let diff = shown.as_ref().map(|change| self.diff_view(thread_id, change, file_text.as_deref(), &data.notes, cx));
        let scroll = v_flex().id("mmwm-review").flex_1().min_h_0().overflow_y_scroll().gap(px(10.)).child(header).child(v_flex().children(files)).children(diff);
        v_flex()
            .size_full()
            .p(px(12.))
            .gap(px(10.))
            .child(scroll)
            .child(self.review_actions(thread_id, &data, cx))
            .child(self.ship_actions(thread_id, &data, facts.as_ref(), cx))
            .into_any_element()
    }

    fn diff_view(&self, thread_id: &str, change: &FileChange, file_text: Option<&str>, notes: &[ReviewNote], cx: &mut Context<Self>) -> Div {
        let hover = look::hover_fill(cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, line) in numbered(&change.lines, file_text).into_iter().enumerate() {
            let sign = match line.kind {
                DiffLineKind::Added => "+",
                DiffLineKind::Removed => "-",
                _ => " ",
            };
            let number = line.number;
            let target = number.map(|number| NoteTarget { path: change.path.clone(), line: number, excerpt: line.text.clone() });
            let gutter = div()
                .id(SharedString::from(format!("mmwm-diff-line-{index}")))
                .w(px(30.))
                .flex_none()
                .text_color(look::faint(cx))
                .child(number.map(|number| number.to_string()).unwrap_or_default())
                .when_some(target, |gutter, target| {
                    gutter.cursor_pointer().hover(move |style| style.bg(hover)).on_click(cx.listener(move |this, _, window, cx| {
                        this.review.noting = Some(target.clone());
                        this.review.line_note.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                            input.focus(window, cx);
                        });
                        cx.notify();
                    }))
                });
            rows.push(
                h_flex()
                    .px(px(6.))
                    .gap(px(6.))
                    .when_some(line_fill(line.kind, cx), |row, fill| row.bg(fill))
                    .child(gutter)
                    .child(div().w(px(8.)).flex_none().text_color(look::muted(cx)).child(sign))
                    .child(div().flex_1().min_w_0().truncate().text_color(if line.kind == DiffLineKind::Hunk { look::faint(cx) } else { look::ink(cx) }).child(line.text.clone()))
                    .into_any_element(),
            );
            let Some(number) = number else { continue };
            for note in notes.iter().filter(|note| same_file(&note.path, &change.path) && note.end_line == number) {
                let (hub, thread, note_id) = (self.hub.clone(), thread_id.to_string(), note.id.clone());
                rows.push(note_box(note, move |_, _, _| hub.send(HubCall::ReviewNoteRemove { thread_id: thread.clone(), note_id: note_id.clone() }), cx).into_any_element());
            }
            if self.review.noting.as_ref().is_some_and(|noting| noting.path == change.path && noting.line == number) {
                rows.push(self.note_editor(thread_id, cx).into_any_element());
            }
        }
        v_flex().border_1().border_color(look::box_edge(cx)).py(px(2.)).font_family(look::mono(cx)).text_size(px(11.)).children(rows)
    }

    fn note_editor(&self, thread_id: &str, cx: &mut Context<Self>) -> Div {
        let thread = thread_id.to_string();
        let add = look::ink_button("mmwm-note-add", "Add note", cx).on_click(cx.listener(move |this, _, window, cx| this.add_line_note(thread.clone(), window, cx)));
        let cancel = look::outline_button("mmwm-note-cancel", "Cancel", cx).on_click(cx.listener(|this, _, _, cx| {
            this.review.noting = None;
            cx.notify();
        }));
        v_flex()
            .mx(px(6.))
            .my(px(4.))
            .p(px(8.))
            .gap(px(6.))
            .bg(look::card_bg(cx))
            .border_1()
            .border_color(look::box_edge(cx))
            .font_family(cx.theme().font_family.clone())
            .child(Input::new(&self.review.line_note))
            .child(h_flex().gap(px(6.)).justify_end().child(cancel).child(add))
    }

    fn add_line_note(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.review.line_note.read(cx).value().trim().to_string();
        let Some(target) = self.review.noting.take() else { return };
        if !text.is_empty() {
            let id = format!("{}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_millis()).unwrap_or(0), target.line);
            let note = ReviewNote { id, path: target.path, side: NoteSide::New, start_line: target.line, end_line: target.line, excerpt: target.excerpt, text };
            self.hub.send(HubCall::ReviewNoteAdd { thread_id, note });
        }
        self.review.line_note.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn review_file_row(&self, change: &FileChange, selected: bool, notes: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hover = look::hover_fill(cx);
        let path = change.path.clone();
        h_flex()
            .id(SharedString::from(format!("mmwm-review-file-{}", change.path)))
            .h(px(28.))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .cursor_pointer()
            .when(selected, |row| row.bg(look::selected_fill(cx)))
            .when(!selected, move |row| row.hover(move |style| style.bg(hover)))
            .child(ui::mirai_icon("file").size(px(13.)).text_color(look::muted(cx)))
            .child(div().flex_1().min_w_0().truncate().font_family(look::mono(cx)).text_size(px(12.)).child(file_name(&change.path)))
            .when(notes > 0, |row| row.child(look::mono_text(format!("{notes} notes"), 10.5, look::amber(cx), cx)))
            .when(change.added > 0, |row| row.child(look::mono_text(format!("+{}", change.added), 11., look::green(cx), cx)))
            .when(change.removed > 0, |row| row.child(look::mono_text(format!("−{}", change.removed), 11., look::red(cx), cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.review_file = Some(path.clone());
                this.review.noting = None;
                cx.notify();
            }))
    }

    fn review_actions(&self, thread_id: &str, data: &ReviewData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (approve_id, send_back_id, notes_id) = (thread_id.to_string(), thread_id.to_string(), thread_id.to_string());
        let approve = look::ink_button("mmwm-review-approve", "Approve", cx).flex_1().on_click(cx.listener(move |this, _, _, _| {
            this.hub.send(HubCall::ReviewSeen { thread_id: approve_id.clone(), reader_thread: None });
        }));
        let send_back = look::outline_button("mmwm-review-send-back", "Send back", cx).flex_1().on_click(cx.listener(move |this, _, window, cx| this.send_back(send_back_id.clone(), window, cx)));
        let notes = data.notes.len();
        let send_notes = (notes > 0).then(|| {
            let label = if notes == 1 { "Send 1 note to the worker".to_string() } else { format!("Send {notes} notes to the worker") };
            look::outline_button("mmwm-review-send-notes", label, cx).w_full().on_click(cx.listener(move |this, _, _, cx| {
                this.hub.send(HubCall::ThreadSendReview { thread_id: notes_id.clone() });
                cx.notify();
            }))
        });
        v_flex().gap(px(8.)).children(send_notes).child(Input::new(&self.review_note)).child(h_flex().gap(px(8.)).child(approve).child(send_back))
    }

    /// Commit (only this thread's files), then Push + Create PR from a branch of its own.
    fn ship_actions(&self, thread_id: &str, data: &ReviewData, facts: Option<&RepoFacts>, cx: &mut Context<Self>) -> AnyElement {
        let Some(facts) = facts.filter(|facts| facts.is_repo) else { return div().into_any_element() };
        let to_commit = uncommitted_paths(&data.changes, facts);
        let busy = self.review.busy;
        let commit = (!to_commit.is_empty()).then(|| {
            let (thread, title, paths) = (thread_id.to_string(), data.title.clone(), to_commit.clone());
            let label = if busy == Some("Committing") { "Committing…".to_string() } else { format!("Commit {} files", paths.len()) };
            h_flex()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(Input::new(&self.review.commit_message)))
                .child(look::outline_button("mmwm-review-commit", label, cx).flex_none().on_click(cx.listener(move |this, _, window, cx| this.commit_thread(thread.clone(), title.clone(), paths.clone(), window, cx))))
        });
        let pr = match &data.pr {
            Some(pr) => {
                let url = pr.url.clone();
                Some(look::outline_button("mmwm-review-open-pr", format!("Open pull request #{}", pr.number), cx).w_full().on_click(move |_, _, cx| cx.open_url(&url)))
            }
            None if can_open_pr(facts) && to_commit.is_empty() => {
                let (thread, folder, title, body) = (thread_id.to_string(), data.folder.clone(), data.title.clone(), data.last_answer.chars().take(PR_BODY_LIMIT).collect::<String>());
                let facts = facts.clone();
                let label = if busy == Some("Pushing") { "Pushing and opening…".to_string() } else { format!("Push {} and create PR into {}", facts.branch, facts.base) };
                Some(look::outline_button("mmwm-review-pr", label, cx).w_full().on_click(cx.listener(move |this, _, _, cx| this.open_pr(thread.clone(), folder.clone(), facts.clone(), title.clone(), body.clone(), cx))))
            }
            None => None,
        };
        let worktree = facts.main_folder.clone().map(|main_folder| {
            let merge = to_commit.is_empty().then(|| {
                let (thread, branch, main_branch, title, main) = (thread_id.to_string(), facts.branch.clone(), facts.main_branch.clone(), data.title.clone(), main_folder.clone());
                let label = if busy == Some("Merging") { "Merging…".to_string() } else { format!("Merge into {main_branch}") };
                look::ink_button("mmwm-review-merge", label, cx).flex_1().on_click(cx.listener(move |this, _, _, cx| this.merge_worktree(thread.clone(), main.clone(), main_branch.clone(), branch.clone(), title.clone(), cx)))
            });
            let (thread, branch, folder) = (thread_id.to_string(), facts.branch.clone(), data.folder.clone());
            let remove = look::outline_button("mmwm-review-remove-worktree", "Remove worktree", cx).flex_1().on_click(cx.listener(move |this, _, _, cx| this.remove_worktree(thread.clone(), main_folder.clone(), folder.clone(), branch.clone(), cx)));
            h_flex().gap(px(8.)).children(merge).child(remove)
        });
        let result = self.review.result.clone().map(|result| {
            let (text, color) = match result {
                Ok(text) => (text, look::green(cx)),
                Err(text) => (text, look::red(cx)),
            };
            div().text_size(px(12.)).text_color(color).child(text)
        });
        if commit.is_none() && pr.is_none() && worktree.is_none() && result.is_none() {
            return div().into_any_element();
        }
        v_flex().pt(px(10.)).gap(px(8.)).border_t_1().border_color(look::hairline(cx)).children(commit).children(worktree).children(pr).children(result).into_any_element()
    }

    fn commit_thread(&mut self, thread_id: String, title: String, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.review.busy.is_some() {
            return;
        }
        let typed = self.review.commit_message.read(cx).value().trim().to_string();
        let message = if typed.is_empty() { title } else { typed };
        let Some(folder) = self.hub.read().thread(&thread_id).map(|thread| thread.cwd.clone()) else { return };
        self.review.busy = Some("Committing");
        self.review.result = None;
        self.review.commit_message.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { thread_ship::commit_paths(Path::new(&folder), &paths, &message) }).await;
            let _ = this.update(cx, |this, cx| {
                this.review.busy = None;
                this.review.result = Some(done);
                this.review.forget_facts();
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs one git step in the background and shows its result under the buttons.
    fn run_ship_step(&mut self, label: &'static str, step: impl FnOnce() -> Result<String, String> + Send + 'static, after: impl FnOnce(&mut Self, &Result<String, String>) + 'static, cx: &mut Context<Self>) {
        if self.review.busy.is_some() {
            return;
        }
        self.review.busy = Some(label);
        self.review.result = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { step() }).await;
            let _ = this.update(cx, |this, cx| {
                this.review.busy = None;
                this.review.forget_facts();
                after(this, &done);
                this.review.result = Some(done);
                cx.notify();
            });
        })
        .detach();
    }

    fn merge_worktree(&mut self, _thread_id: String, main_folder: String, main_branch: String, branch: String, title: String, cx: &mut Context<Self>) {
        self.run_ship_step("Merging", move || thread_ship::merge_into_main(Path::new(&main_folder), &main_branch, &branch, &title), |_, _| {}, cx);
    }

    /// Removes the worktree; the thread carries on in the main project, and the worktree leaves the project list.
    fn remove_worktree(&mut self, thread_id: String, main_folder: String, folder: String, branch: String, cx: &mut Context<Self>) {
        let (main, worktree) = (main_folder.clone(), folder.clone());
        let after = move |this: &mut Self, done: &Result<String, String>| {
            if done.is_ok() {
                this.hub.send(HubCall::ThreadSetCwd { thread_id, cwd: hub::windows_folder(&main_folder) });
                this.hub.send(HubCall::Project(hub::ProjectCall::Remove { folder }));
            }
        };
        self.run_ship_step("Removing", move || thread_ship::remove_worktree(Path::new(&main), Path::new(&worktree), &branch), after, cx);
    }

    fn open_pr(&mut self, thread_id: String, folder: String, facts: RepoFacts, title: String, body: String, cx: &mut Context<Self>) {
        if self.review.busy.is_some() {
            return;
        }
        self.review.busy = Some("Pushing");
        self.review.result = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let read_folder = folder.clone();
            let branch = facts.branch.clone();
            let opened = cx
                .background_executor()
                .spawn(async move {
                    let top = Path::new(&read_folder);
                    git_panel::git_assist::gh_ready()?;
                    thread_ship::push(top, &facts.branch, facts.has_upstream)?;
                    git_panel::git_assist::create_pull_request(top, &facts.base, &title, &body, false)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.review.busy = None;
                this.review.forget_facts();
                match opened {
                    Ok(url) => {
                        let number = thread_ship::pr_number(&url).unwrap_or(0);
                        this.hub.send(HubCall::ThreadSetPr { thread_id, pr: PrLink { number, url: url.clone(), branch, folder } });
                        this.review.result = Some(Ok(format!("Pull request created: {url}")));
                    }
                    Err(error) => this.review.result = Some(Err(error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The note (or a plain default) goes back to the worker, which works on it again.
    pub(crate) fn send_back(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.review_note.read(cx).value().trim().to_string();
        let note = if typed.is_empty() { DEFAULT_FIX_NOTE.to_string() } else { typed };
        self.hub.send(HubCall::ReviewFix { thread_id, note, caller_thread: None });
        self.review_note.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str) -> FileChange {
        FileChange { path: path.into(), ..Default::default() }
    }

    #[::core::prelude::v1::test]
    fn only_the_threads_own_uncommitted_files_are_committed() {
        let facts = RepoFacts { is_repo: true, uncommitted: vec!["crates/mmwm/src/a.rs".into(), "other.rs".into()], ..Default::default() };
        assert_eq!(uncommitted_paths(&[change("src/a.rs"), change("src/b.rs")], &facts), vec!["src/a.rs".to_string()]);
    }

    #[::core::prelude::v1::test]
    fn no_pull_request_from_the_base_branch() {
        let facts = RepoFacts { is_repo: true, github: true, branch: "main".into(), base: "main".into(), ..Default::default() };
        assert!(!can_open_pr(&facts));
        assert!(can_open_pr(&RepoFacts { branch: "fix-tabs".into(), ..facts }));
    }
}
