//! What you do inside a diff: keep or undo a block, put it back, and write notes on lines.

use std::rc::Rc;

use agent::review_notes::{NoteSide, ReviewNote};
use git_panel::git_patch::{put_back_patch, revert_patch};
use git_panel::hunk_patch::build_hunk_patch;
use gpui_kit::*;
use hub::HubCall;

use super::state::{LoadedDiff, NoteTarget, UndoneBlock};
use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::window::regions::Region;

impl MmwmWindow {
    /// The patch that holds one block's changes.
    pub(super) fn block_patch(&self, diff: &LoadedDiff, index: usize) -> Option<String> {
        let block = diff.blocks.get(index)?;
        let path = diff.repo.as_ref().map_or(diff.key.path.as_str(), |(_, path)| path.as_str());
        build_hunk_patch(path, &diff.rows[block.start..block.end])
    }

    pub(super) fn keep_block(&mut self, diff: &LoadedDiff, index: usize, cx: &mut Context<Self>) {
        play(Sound::Confirm);
        if let Some(patch) = self.block_patch(diff, index) {
            self.review.kept.insert(patch);
        }
        self.redraw(Region::Page, cx);
    }

    pub(super) fn undo_block(&mut self, diff: Rc<LoadedDiff>, index: usize, cx: &mut Context<Self>) {
        let (Some(patch), Some((top, _)), Some(block)) = (self.block_patch(&diff, index), diff.repo.clone(), diff.blocks.get(index).cloned()) else { return };
        let undone = UndoneBlock { path: diff.key.path.clone(), top: top.clone(), patch: patch.clone(), line: block.line, name: block.name };
        self.run_block_step(move || revert_patch(&top, &patch), move |this| this.review.undone.push(undone), Sound::Removed, cx);
    }

    pub(super) fn put_block_back(&mut self, block: UndoneBlock, cx: &mut Context<Self>) {
        let (top, patch) = (block.top.clone(), block.patch.clone());
        self.run_block_step(move || put_back_patch(&top, &patch), move |this| this.review.undone.retain(|undone| *undone != block), Sound::Confirm, cx);
    }

    /// Runs one `git apply` in the background, then reads the file's diff again.
    fn run_block_step(&mut self, step: impl FnOnce() -> Result<(), String> + Send + 'static, after: impl FnOnce(&mut Self) + 'static, sound: Sound, cx: &mut Context<Self>) {
        if self.review.busy.is_some() {
            return;
        }
        self.review.busy = Some("Changing the file");
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { step() }).await;
            let _ = this.update(cx, |this, cx| {
                this.review.busy = None;
                match done {
                    Ok(()) => {
                        play(sound);
                        after(this);
                        this.review.result = None;
                        this.review.reloads += 1;
                        this.review.forget_facts();
                    }
                    Err(problem) => {
                        play(Sound::Error);
                        this.review.result = Some(Err(format!("The file changed meanwhile, so this block does not fit any more: {problem}")));
                        this.review.reloads += 1;
                    }
                }
                this.redraw(Region::Page, cx);
            });
        })
        .detach();
    }

    pub(super) fn start_line_note(&mut self, target: NoteTarget, window: &mut Window, cx: &mut Context<Self>) {
        play(Sound::Select);
        self.review.noting = Some(target);
        self.review.line_note.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.redraw(Region::Page, cx);
    }

    pub(super) fn add_line_note(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.review.line_note.read(cx).value().trim().to_string();
        let Some(target) = self.review.noting.take() else { return };
        if !text.is_empty() {
            play(Sound::Confirm);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_millis()).unwrap_or(0);
            let note = ReviewNote { id: format!("{now}-{}", target.line), path: target.path, side: NoteSide::New, start_line: target.line, end_line: target.line, excerpt: target.excerpt, text };
            self.hub_then_redraw(HubCall::ReviewNoteAdd { thread_id, note }, cx);
        }
        self.review.line_note.update(cx, |input, cx| input.set_value("", window, cx));
        self.redraw(Region::Page, cx);
    }

    pub(super) fn remove_line_note(&mut self, thread_id: &str, note_id: &str, cx: &mut Context<Self>) {
        play(Sound::Removed);
        self.hub_then_redraw(HubCall::ReviewNoteRemove { thread_id: thread_id.to_string(), note_id: note_id.to_string() }, cx);
    }

    /// Notes are not part of what the hub watch compares, so the page is drawn once the call is done.
    pub(super) fn hub_then_redraw(&self, call: HubCall, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let _ = hub.call(call).await;
            let _ = this.update(cx, |this, cx| this.redraw(Region::Page, cx));
        })
        .detach();
    }
}
