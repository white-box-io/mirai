//! What the buttons do. Each git command runs on a background thread, then the panel refreshes.

use gpui_kit::*;

use crate::git_cli::{ChangedFile, Commit};
use crate::git_ops::{self, InProgress, OperationResult};
use crate::{GitPanel, GitPanelEvent, GitTab, conflict_prompt, dialogs};

type AfterSuccess = fn(&mut GitPanel, &mut Window, &mut Context<GitPanel>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    Fetch,
    Pull,
    Push,
}

impl GitPanel {
    pub(crate) fn run_operation(&mut self, work: impl FnOnce() -> OperationResult + Send + 'static, after_success: Option<AfterSuccess>, window: &mut Window, cx: &mut Context<Self>) {
        self.run_named("Working", work, after_success, window, cx);
    }

    pub(crate) fn tell_busy(&self, cx: &mut Context<Self>) {
        cx.emit(GitPanelEvent::Notice(format!("Git is busy: {}", self.busy_label)));
    }

    pub(crate) fn run_named(&mut self, label: &'static str, work: impl FnOnce() -> OperationResult + Send + 'static, after_success: Option<AfterSuccess>, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            self.tell_busy(cx);
            return;
        }
        self.busy_label = label;
        self.busy = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update_in(cx, |panel, window, cx| panel.finish_operation(result, after_success, window, cx));
        })
        .detach();
    }

    fn finish_operation(&mut self, result: OperationResult, after_success: Option<AfterSuccess>, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = false;
        self.login_notice = match &result {
            Err(message) if crate::git_network::is_login_message(message) => Some(message.clone()),
            _ => None,
        };
        match result {
            Ok(message) => {
                if !message.is_empty() {
                    cx.emit(GitPanelEvent::Notice(message));
                }
                if let Some(after_success) = after_success {
                    after_success(self, window, cx);
                }
            }
            Err(message) => cx.emit(GitPanelEvent::Notice(format!("Git error: {message}"))),
        }
        // A poll that started before the command finished would bring back the old state: drop it and read again.
        self.refresh_task = None;
        self.refreshing = false;
        self.refresh(cx);
        cx.notify();
    }

    pub(crate) fn set_tab(&mut self, tab: GitTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.refresh(cx);
        if tab == GitTab::Branch && !self.branch.loaded {
            self.load_branch_review(cx);
        }
        cx.notify();
    }

    pub(crate) fn toggle_file(&mut self, file: &ChangedFile, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        let paths = vec![file.path.clone()];
        let unstage = file.is_staged() && file.unstaged.is_none();
        if self.busy {
            self.tell_busy(cx);
            return;
        }
        let toggled_path = file.path.clone();
        self.show_staged_now(|candidate| candidate.path == toggled_path, !unstage, cx);
        if unstage {
            self.run_operation(move || git_ops::unstage(&top, &paths), None, window, cx);
        } else {
            self.run_operation(move || git_ops::stage(&top, &paths), None, window, cx);
        }
    }

    pub(crate) fn toggle_all(&mut self, stage_everything: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        if self.busy {
            self.tell_busy(cx);
            return;
        }
        self.show_staged_now(|_| true, stage_everything, cx);
        if stage_everything {
            self.run_operation(move || git_ops::stage_all(&top), None, window, cx);
        } else {
            self.run_operation(move || git_ops::unstage_all(&top), None, window, cx);
        }
    }

    pub(crate) fn confirm_discard(&mut self, file: ChangedFile, window: &mut Window, cx: &mut Context<Self>) {
        let title = format!("Discard changes to {}?", file.path);
        let detail = "The changes are lost. This cannot be undone.".to_string();
        let panel = cx.entity();
        dialogs::confirm_danger(&panel, title, detail, "Discard", move |panel, window, cx| panel.discard(file.clone(), window, cx), window, cx);
    }

    fn discard(&mut self, file: ChangedFile, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_operation(move || git_ops::discard(&top, &file), None, window, cx);
    }

    pub(crate) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        let summary = self.summary.read(cx).value().trim().to_string();
        let description = self.description.read(cx).value().to_string();
        if summary.is_empty() {
            cx.emit(GitPanelEvent::Notice("Write a summary first".into()));
            return;
        }
        if !self.has_staged_files() {
            cx.emit(GitPanelEvent::Notice("Tick at least one file to commit".into()));
            return;
        }
        self.last_commit_summary = Some(summary.clone());
        self.run_named("Commit", move || git_ops::commit(&top, &summary, &description), Some(Self::clear_commit_box), window, cx);
    }

    fn clear_commit_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.summary.update(cx, |input, cx| input.set_value("", window, cx));
        self.description.update(cx, |input, cx| input.set_value("", window, cx));
    }

    pub(crate) fn has_staged_files(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|snapshot| snapshot.status.files.iter().any(ChangedFile::is_staged))
    }

    pub(crate) fn sync(&mut self, action: SyncAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = &self.snapshot else { return };
        let top = snapshot.top.clone();
        let branch = snapshot.status.branch.name.clone();
        let has_upstream = snapshot.status.branch.upstream.is_some();
        let forget_undo: Option<AfterSuccess> = Some(|panel, _, _| panel.last_commit_summary = None);
        match action {
            SyncAction::Fetch => self.run_named("Fetch", move || git_ops::fetch(&top), None, window, cx),
            SyncAction::Pull => self.run_named("Pull", move || git_ops::pull(&top), forget_undo, window, cx),
            SyncAction::Push => self.run_named("Push", move || git_ops::push(&top, &branch, has_upstream), forget_undo, window, cx),
        }
    }

    pub(crate) fn stash_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_named("Stash", move || git_ops::stash_push(&top, "Stashed from Mirai"), None, window, cx);
    }

    pub(crate) fn pop_stash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        if self.snapshot.as_ref().is_some_and(|snapshot| snapshot.stashes.is_empty()) {
            cx.emit(GitPanelEvent::Notice("No stash to restore".into()));
            return;
        }
        self.run_named("Pop stash", move || git_ops::stash_pop(&top), None, window, cx);
    }

    pub(crate) fn apply_stash_at(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_named("Apply stash", move || git_ops::stash_apply(&top, index), None, window, cx);
    }

    pub(crate) fn pop_stash_at(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_named("Pop stash", move || git_ops::stash_pop_at(&top, index), None, window, cx);
    }

    pub(crate) fn confirm_drop_stash(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let panel = cx.entity();
        let title = format!("Drop {}?", git_ops::stash_ref(index));
        let detail = "The stashed changes are lost. This cannot be undone.".to_string();
        dialogs::confirm_danger(&panel, title, detail, "Drop", move |panel, window, cx| panel.drop_stash(index, window, cx), window, cx);
    }

    fn drop_stash(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_named("Drop stash", move || git_ops::stash_drop(&top, index), None, window, cx);
    }

    pub(crate) fn switch_branch(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_named("Switch branch", move || git_ops::switch_branch(&top, &name), Some(|panel, _, _| panel.last_commit_summary = None), window, cx);
    }

    pub(crate) fn create_branch(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_operation(move || git_ops::create_branch(&top, &name), Some(|panel, _, _| panel.last_commit_summary = None), window, cx);
    }

    pub(crate) fn confirm_undo_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panel = cx.entity();
        let detail = "The commit is removed. Its changes stay staged.".to_string();
        dialogs::confirm_danger(&panel, "Undo the last commit?".to_string(), detail, "Undo commit", |panel, window, cx| panel.undo_commit(window, cx), window, cx);
    }

    fn undo_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_operation(move || git_ops::undo_last_commit(&top), Some(|panel, _, _| panel.last_commit_summary = None), window, cx);
    }

    pub(crate) fn conflicted_files(&self) -> Vec<String> {
        let files = self.snapshot.as_ref().map(|snapshot| snapshot.status.files.as_slice()).unwrap_or_default();
        files.iter().filter(|file| file.conflicted).map(|file| file.path.clone()).collect()
    }

    pub(crate) fn open_conflict(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some(top) = self.top() {
            cx.emit(GitPanelEvent::OpenConflict { top, path });
        }
    }

    pub(crate) fn resolve_with_agent(&mut self, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        let files = self.conflicted_files();
        let prompt = conflict_prompt::conflict_prompt(&files);
        cx.emit(GitPanelEvent::ResolveConflicts { folder: top, files, prompt });
    }

    pub(crate) fn confirm_abort(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.snapshot.as_ref().and_then(|snapshot| snapshot.in_progress) else { return };
        let name = if kind == InProgress::Rebase { "rebase" } else { "merge" };
        let panel = cx.entity();
        let detail = format!("The {name} stops and your files go back to how they were before it.");
        dialogs::confirm_danger(&panel, format!("Abort the {name}?"), detail, "Abort", |panel, window, cx| panel.abort(window, cx), window, cx);
    }

    fn abort(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(top), Some(kind)) = (self.top(), self.snapshot.as_ref().and_then(|snapshot| snapshot.in_progress)) else { return };
        self.run_operation(move || git_ops::abort(&top, kind), None, window, cx);
    }

    pub(crate) fn continue_in_progress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(top), Some(kind)) = (self.top(), self.snapshot.as_ref().and_then(|snapshot| snapshot.in_progress)) else { return };
        self.run_operation(move || git_ops::continue_operation(&top, kind), None, window, cx);
    }

    pub(crate) fn merge_from_origin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_operation(move || git_ops::merge_upstream(&top), None, window, cx);
    }

    pub(crate) fn init_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        self.run_operation(move || git_ops::init(&root), None, window, cx);
    }

    pub(crate) fn open_file(&mut self, file: &ChangedFile, cx: &mut Context<Self>) {
        if let Some(top) = self.top() {
            cx.emit(GitPanelEvent::OpenFile(top.join(&file.path)));
        }
    }

    pub(crate) fn copy_path(&mut self, file: &ChangedFile, cx: &mut Context<Self>) {
        if let Some(top) = self.top() {
            let full_path = top.join(&file.path).to_string_lossy().replace('/', "\\");
            cx.write_to_clipboard(ClipboardItem::new_string(full_path));
        }
    }

    pub(crate) fn show_working_diff(&mut self, file: ChangedFile, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.selected_path = Some(file.path.clone());
        cx.notify();
        let title = format!("{}  HEAD \u{2194} working copy", file.path);
        self.emit_diff(title, move || git_ops::working_diff(&top, &file), cx);
    }

    pub(crate) fn show_commit_diff(&mut self, commit: Commit, path: String, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        let title = format!("{path}  {}", commit.short_hash);
        self.emit_diff(title, move || git_ops::commit_diff(&top, &commit.hash, &path), cx);
    }

    fn emit_diff(&mut self, title: String, work: impl FnOnce() -> Vec<office::side_by_side::SideRow> + Send + 'static, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let rows = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update(cx, |_, cx| cx.emit(GitPanelEvent::ShowDiff { title, rows }));
        })
        .detach();
    }

    pub(crate) fn select_commit(&mut self, commit: Commit, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.selected_commit = Some(commit.clone());
        self.commit_files.clear();
        self.commit_files_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let hash = commit.hash.clone();
            let files = cx.background_executor().spawn(async move { git_ops::read_commit_files(&top, &hash) }).await;
            let _ = this.update(cx, |panel, cx| {
                if panel.selected_commit.as_ref().is_some_and(|selected| selected.hash == commit.hash) {
                    panel.commit_files = files;
                    panel.commit_files_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn close_commit(&mut self, cx: &mut Context<Self>) {
        self.selected_commit = None;
        self.commit_files.clear();
        self.commit_files_loading = false;
        cx.notify();
    }
}
