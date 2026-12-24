//! "Go back": puts files back as they were before one of your messages. You pick which; files that you or another
//! thread changed start unpicked. The files are saved first, so the chat offers Undo afterwards.

use agent::checkpoints::{self, RestorePlan};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::ages;
use crate::kit::{Sound, play};
use crate::window::regions::Region;

#[derive(Clone, Debug, PartialEq)]
pub struct RestoreFile {
    pub path: String,
    /// The file did not exist back then, so going back deletes it.
    pub deletes: bool,
    /// This thread changed it.
    pub by_thread: bool,
    pub picked: bool,
}

pub struct RestoreDialog {
    pub thread_id: String,
    pub turn: usize,
    pub at: String,
    /// None while the files are compared.
    pub files: Option<Vec<RestoreFile>>,
    pub problem: Option<String>,
    pub working: bool,
}

pub struct WentBack {
    pub thread_id: String,
    pub at: String,
    pub files: usize,
}

fn same_file(left: &str, right: &str) -> bool {
    let clean = |path: &str| path.replace('\\', "/").trim_start_matches("./").to_lowercase();
    let (left, right) = (clean(left), clean(right));
    left == right || left.ends_with(&format!("/{right}")) || right.ends_with(&format!("/{left}"))
}

fn files_of(plan: RestorePlan, touched: &[String]) -> Vec<RestoreFile> {
    let file = |path: String, deletes: bool| {
        let by_thread = touched.iter().any(|touched| same_file(touched, &path));
        RestoreFile { path, deletes, by_thread, picked: by_thread }
    };
    let mut files: Vec<RestoreFile> = plan.changed.into_iter().map(|path| file(path, false)).collect();
    files.extend(plan.removed.into_iter().map(|path| file(path, true)));
    files.sort_by(|left, right| right.by_thread.cmp(&left.by_thread).then_with(|| left.path.cmp(&right.path)));
    files
}

impl RestoreDialog {
    pub fn picked(&self) -> Vec<String> {
        self.files.iter().flatten().filter(|file| file.picked).map(|file| file.path.clone()).collect()
    }
}

impl MmwmWindow {
    pub(super) fn open_restore(&mut self, thread_id: String, turn: usize, cx: &mut Context<Self>) {
        let (busy, sent, touched) = {
            let hub = self.hub.read();
            let Some(thread) = hub.thread(&thread_id) else { return };
            let touched: Vec<String> = thread.files_touched.iter().cloned().chain(thread.changes.iter().map(|change| change.path.clone())).collect();
            (thread.is_busy(), thread.sent_at.get(&turn).copied(), touched)
        };
        if busy {
            play(Sound::Error);
            self.show_notice("Stop the agent first, then go back.");
            return;
        }
        play(Sound::DialogOpen);
        self.restore = Some(RestoreDialog { thread_id: thread_id.clone(), turn, at: sent.map(ages::short_clock).unwrap_or_default(), files: None, problem: None, working: false });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (asked_for, plan_thread) = (thread_id.clone(), thread_id);
            let plan = cx.background_executor().spawn(async move { checkpoints::plan_restore(&plan_thread, turn) }).await;
            let _ = this.update(cx, |this, cx| {
                let Some(dialog) = this.restore.as_mut().filter(|dialog| dialog.thread_id == asked_for && dialog.turn == turn) else { return };
                match plan {
                    Ok(plan) => dialog.files = Some(files_of(plan, &touched)),
                    Err(problem) => dialog.problem = Some(format!("{problem:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn close_restore(&mut self, cx: &mut Context<Self>) {
        play(Sound::PanelClose);
        self.restore = None;
        cx.notify();
    }

    pub(super) fn pick_restore_file(&mut self, index: usize, cx: &mut Context<Self>) {
        let file = self.restore.as_mut().and_then(|dialog| dialog.files.as_mut()).and_then(|files| files.get_mut(index));
        if let Some(file) = file {
            play(Sound::Toggle);
            file.picked = !file.picked;
            cx.notify();
        }
    }

    pub(super) fn go_back_to_files(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.restore.as_mut().filter(|dialog| !dialog.working) else { return };
        let picked = dialog.picked();
        if picked.is_empty() {
            return;
        }
        dialog.working = true;
        let (thread_id, turn, at) = (dialog.thread_id.clone(), dialog.turn, dialog.at.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let restore_thread = thread_id.clone();
            let done = cx.background_executor().spawn(async move { checkpoints::restore_files(&restore_thread, turn, &picked) }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(done) => {
                        play(Sound::Confirm);
                        this.restore = None;
                        this.went_back = Some(WentBack { thread_id, at, files: done.count() });
                    }
                    Err(problem) => {
                        play(Sound::Error);
                        if let Some(dialog) = &mut this.restore {
                            dialog.working = false;
                            dialog.problem = Some(format!("{problem:#}"));
                        }
                    }
                }
                this.end_row_changed(cx);
            });
        })
        .detach();
    }

    pub(super) fn undo_going_back(&mut self, thread_id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { checkpoints::undo_restore(&thread_id) }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(_) => {
                        play(Sound::Confirm);
                        this.went_back = None;
                    }
                    Err(problem) => {
                        play(Sound::Error);
                        this.show_notice(format!("Could not undo: {problem:#}"));
                    }
                }
                this.end_row_changed(cx);
            });
        })
        .detach();
    }

    /// The chat's last row got a line or lost one.
    fn end_row_changed(&mut self, cx: &mut Context<Self>) {
        self.timeline.remeasure(self.timeline.blocks.len());
        self.redraw(Region::Page, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn only_the_threads_own_files_start_picked() {
        let plan = RestorePlan { changed: vec!["src/a.rs".into(), "src/b.rs".into()], removed: vec!["src/new.rs".into()] };
        let files = files_of(plan, &["C:\\work\\src\\a.rs".into(), "src/new.rs".into()]);
        let seen: Vec<(&str, bool, bool)> = files.iter().map(|file| (file.path.as_str(), file.deletes, file.picked)).collect();
        assert_eq!(seen, [("src/a.rs", false, true), ("src/new.rs", true, true), ("src/b.rs", false, false)]);
        assert!(!same_file("xa.rs", "a.rs"));
    }
}
