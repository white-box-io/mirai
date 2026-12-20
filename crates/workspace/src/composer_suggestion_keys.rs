//! Up and Down move the highlight in an open suggestion list (/ commands, @ files, @ team members).
//! The text box binds Up and Down to cursor moves, which run before key-down listeners,
//! so these catch the actions in the capture phase while a list is open.

use gpui_kit::component::input::{MoveDown, MoveUp};
use gpui_kit::*;

use crate::{MiraiWindow, thread_extras};

impl MiraiWindow {
    pub(crate) fn on_suggestions_move_up(&mut self, _: &MoveUp, _: &mut Window, cx: &mut Context<Self>) {
        self.move_suggestion_highlight("up", cx);
    }

    pub(crate) fn on_suggestions_move_down(&mut self, _: &MoveDown, _: &mut Window, cx: &mut Context<Self>) {
        self.move_suggestion_highlight("down", cx);
    }

    fn move_suggestion_highlight(&mut self, key: &str, cx: &mut Context<Self>) {
        let command_count = self.matching_commands(cx).len();
        let file_count = self.file_suggestions.len();
        if command_count > 0 {
            self.command_highlight = thread_extras::highlight_after_key(key, self.command_highlight, command_count).unwrap_or(0);
        } else if file_count > 0 {
            self.file_highlight = thread_extras::highlight_after_key(key, self.file_highlight, file_count).unwrap_or(0);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }
}
