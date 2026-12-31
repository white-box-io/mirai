//! What the keys do in the message box: Enter, Tab and Esc on an open list, sent prompts on Up and Down.

use agent::thread::ThreadState;
use gpui_kit::*;
use hub::HubCall;

use super::composer_drafts;
use crate::MiraiWindow;
use crate::thread_extras;

impl MiraiWindow {
    pub(crate) fn on_composer_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Empty box and an upload waiting in this thread: Enter uploads, as the card's key hint says.
        if self.answer_upload_by_key(true, cx) {
            return;
        }
        let commands = self.matching_commands(cx);
        let text = self.composer.read(cx).value().to_string();
        match thread_extras::completion_text(&commands, self.command_highlight, &text) {
            Some(completed) => self.set_composer_text(completed, window, cx),
            None => self.send_and_remember(window, cx),
        }
    }

    /// Up and Down walk the sent prompts; Esc on an empty box stops a running reply. True when the key was used.
    fn on_history_or_stop_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.composer.read(cx).focus_handle(cx).is_focused(window) {
            return false;
        }
        let text = self.composer.read(cx).value().to_string();
        let thread_key = composer_drafts::thread_key(self.selected_thread.as_deref());
        let recalled = match key {
            "up" => composer_drafts::recall_older(&thread_key, &text),
            "down" => composer_drafts::recall_newer(&thread_key, &text),
            // Esc refuses a waiting upload before it would stop the reply (the agent waits on that answer).
            "escape" => return self.answer_upload_by_key(false, cx) || self.stop_running_reply(&text),
            _ => return false,
        };
        let Some(recalled) = recalled else { return false };
        self.composer.update(cx, |composer, cx| composer.set_value(recalled, window, cx));
        true
    }

    fn stop_running_reply(&self, composer_text: &str) -> bool {
        let Some(thread_id) = self.selected_thread.clone().filter(|_| composer_text.is_empty()) else { return false };
        let running = self.hub.read().thread(&thread_id).is_some_and(|thread| thread.state == ThreadState::Running);
        if running {
            agent::sounds::play(agent::sounds::Sound::Cancelled);
            self.hub.send(HubCall::StopThread { thread_id });
        }
        running
    }

    pub(crate) fn on_composer_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.matching_commands(cx).len();
        let key = event.keystroke.key.as_str();
        let plain_key = !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt && !event.keystroke.modifiers.shift && !event.keystroke.modifiers.platform;
        if count == 0 && plain_key && self.file_suggestions.is_empty() && self.on_history_or_stop_key(key, window, cx) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if count == 0 {
            self.on_file_suggestions_key(key, window, cx);
            return;
        }
        match (thread_extras::highlight_after_key(key, self.command_highlight, count), key) {
            (Some(highlight), _) => self.command_highlight = highlight,
            (None, "tab") => self.on_composer_enter(window, cx),
            (None, "escape") => self.set_composer_text(String::new(), window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn on_file_suggestions_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.file_suggestions.len();
        if count == 0 {
            return;
        }
        match (thread_extras::highlight_after_key(key, self.file_highlight, count), key) {
            (Some(highlight), _) => self.file_highlight = highlight,
            (None, "tab") => {
                let chosen = self.file_suggestions[self.file_highlight.min(count - 1)].clone();
                self.choose_file(chosen, window, cx);
            }
            (None, "escape") => {
                self.file_suggestions_dismissed = true;
                self.file_suggestions.clear();
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}
