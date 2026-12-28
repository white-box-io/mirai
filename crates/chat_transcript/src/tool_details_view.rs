//! A tool call as a step on the rail. With input or output, a click on it opens its box: a command's terminal
//! block, else its input and output. Nothing of the output is laid out until it is opened.

use agent::thread::ChatItem;
use gpui_kit::*;

use super::{ChatList, ChatListOf};

const OPEN_KEY_BASE: usize = usize::MAX / 2;

impl ChatList {
    /// A tool call: its step line, and its box when opened.
    pub(super) fn tool_item<V: 'static>(&self, index: usize, item: &ChatItem, thread_id: &str, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> AnyElement {
        let ChatItem::Tool { title, kind, status, details, .. } = item else { return ui::chat_item(index, item, None, thread_id, &self.open_path, Vec::new(), cx) };
        let id = SharedString::from(format!("{}-tool-{thread_id}-{index}", self.id_prefix));
        if details.is_empty() {
            return ui::tool_step(id, title, kind, status, Some(&self.open_path), false, None, None, cx).into_any_element();
        }
        let open = self.open_groups.contains(&(thread_id.to_string(), OPEN_KEY_BASE + index));
        let failed = status == "failed";
        let body = if open { ui::chat::steps::step_body(kind, "", details, None, failed, cx) } else { None };
        let toggle: ui::chat::steps::OnStepClick = Box::new(cx.listener(move |view, _: &ClickEvent, _, cx| {
            of(view).toggle_group(OPEN_KEY_BASE + index, row);
            cx.notify();
        }));
        ui::tool_step(id, title, kind, status, Some(&self.open_path), open, Some(toggle), body, cx).into_any_element()
    }
}
