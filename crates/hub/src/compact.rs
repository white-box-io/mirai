//! Manual compaction. Only an agent with its own `/compact` command (Claude) can do it: Mirai sends the command.
//! Also two small helpers for smart routing, which reads an agent reply and relabels the long prompt it sent.

use agent::thread::{ChatItem, Thread};
use serde_json::{Value, json};

use crate::Hub;

/// The agent's reply text of a turn.
pub(crate) fn summary_from_reply(reply: &[ChatItem]) -> String {
    let parts: Vec<&str> = reply
        .iter()
        .filter_map(|item| match item {
            ChatItem::Agent(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    parts.join("\n").trim().to_string()
}

impl Hub {
    /// Sends `/compact` to a thread that is not running and whose agent has that command.
    pub(crate) fn compact_thread(&mut self, thread_id: &str) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return json!({ "error": "no such thread" }) };
        let thread = &self.threads[thread_index];
        if thread.is_busy() {
            return json!({ "error": "the thread is running; compact it when the turn ends" });
        }
        if thread.session_id.is_none() {
            return json!({ "error": "no open session: nothing to compact" });
        }
        if !thread.commands.iter().any(|command| command.name == "compact") {
            return json!({ "error": "this agent has no /compact command" });
        }
        self.submit(thread_index, "/compact".to_string());
        json!({ "threadId": thread_id, "compacting": "native" })
    }
}

/// The long prompt goes to the agent; the chat shows a short line instead.
pub(crate) fn relabel_last_user_message(thread: &mut Thread, label: &str) {
    if let Some(user_index) = thread.items.iter().rposition(|item| matches!(item, ChatItem::User(_))) {
        thread.items[user_index] = ChatItem::User(label.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_is_the_agent_text_only() {
        let reply = vec![ChatItem::Thought("t".into()), ChatItem::Agent("part one".into()), ChatItem::Note("n".into()), ChatItem::Agent("part two".into())];
        assert_eq!(summary_from_reply(&reply), "part one\npart two");
    }
}
