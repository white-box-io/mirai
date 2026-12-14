//! Hover actions on chat messages: branch a thread from a message, restore the project's files to a turn.

use agent::checkpoints::{self, RestorePlan};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MiraiWindow;
use crate::chat_list::ChatActions;

const FILES_SHOWN: usize = 12;

impl ChatActions for MiraiWindow {
    fn branch_from(&mut self, thread_id: String, item_index: usize, _window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let Ok(answer) = hub.call(HubCall::ThreadBranch { thread_id, upto_item: item_index }).await else { return };
            let Some(new_thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                hub.read().notice.replace(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not branch").to_string());
                return;
            };
            let _ = this.update(cx, |this, cx| this.open_thread(new_thread_id, cx));
        })
        .detach();
    }

    fn restore_to(&mut self, thread_id: String, item_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let ask_thread = thread_id.clone();
            let plan = tokio::task::spawn_blocking(move || checkpoints::plan_restore(&ask_thread, item_index)).await;
            let plan = match plan {
                Ok(Ok(plan)) => plan,
                Ok(Err(error)) => { hub.read().notice.replace(format!("restore: {error}")); return; }
                Err(_) => return,
            };
            if plan.is_empty() {
                hub.read().notice.replace("files already match this point".to_string());
                return;
            }
            let _ = this.update_in(cx, |this, window, cx| this.confirm_restore(thread_id, item_index, plan, window, cx));
        })
        .detach();
    }
}

impl MiraiWindow {
    pub(crate) fn has_session_file(&self, thread_id: &str) -> bool {
        self.hub.read().thread(thread_id).is_some_and(|thread| thread.session_file.is_some())
    }

    /// A new thread that starts from this thread's session summary file; opens it, sends nothing.
    pub(crate) fn continue_in_new_thread(&mut self, thread_id: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let Ok(answer) = hub.call(HubCall::ThreadContinueFromFile { thread_id }).await else { return };
            let Some(new_thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                hub.read().notice.replace(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not continue in a new thread").to_string());
                return;
            };
            let _ = this.update(cx, |this, cx| this.open_thread(new_thread_id, cx));
        })
        .detach();
    }

    fn confirm_restore(&mut self, thread_id: String, item_index: usize, plan: RestorePlan, window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let plan = std::rc::Rc::new(plan);
        window.open_dialog(cx, move |dialog, _, cx| {
            let muted = cx.theme().muted_foreground;
            let hub = hub.clone();
            let thread_id = thread_id.clone();
            let lines = restore_lines(&plan);
            dialog
                .title("Restore files to this point?")
                .child(v_flex().gap_1().text_sm().children(lines.into_iter().map(move |line| div().text_color(muted).truncate().child(line))))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("restore-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("restore-ok").label("Restore").danger())),
                )
                .on_ok(move |_, _, _| {
                    run_restore(hub.clone(), thread_id.clone(), item_index);
                    true
                })
        });
    }
}

fn restore_lines(plan: &RestorePlan) -> Vec<String> {
    let all: Vec<String> = plan.changed.iter().map(|path| format!("rewrite  {path}")).chain(plan.removed.iter().map(|path| format!("delete   {path}"))).collect();
    let hidden = all.len().saturating_sub(FILES_SHOWN);
    let mut lines: Vec<String> = all.into_iter().take(FILES_SHOWN).collect();
    if hidden > 0 {
        lines.push(format!("and {hidden} more"));
    }
    lines
}

fn run_restore(hub: hub::HubHandle, thread_id: String, item_index: usize) {
    tokio::spawn(async move {
        let outcome = tokio::task::spawn_blocking(move || checkpoints::restore(&thread_id, item_index)).await;
        match outcome {
            Ok(Ok(count)) => { hub.read().notice.replace(format!("restored {count} files")); }
            Ok(Err(error)) => { hub.read().notice.replace(format!("restore failed: {error}")); }
            Err(_) => {}
        }
    });
}
