//! Hover actions on chat messages: branch a thread from a message, go back to the files before it (`go_back.rs`).

use gpui_kit::*;
use hub::HubCall;

use crate::MiraiWindow;
use crate::chat_list::ChatActions;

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
        self.go_back_to(thread_id, item_index, window, cx);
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
}
