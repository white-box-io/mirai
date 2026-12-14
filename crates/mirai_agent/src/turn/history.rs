use crate::provider::limits::DEFAULT_MAX_TOKENS;
use crate::provider::{ChatMessage, estimate_tokens};

const RECENT_MESSAGES_KEPT_WHOLE: usize = 6;

#[derive(Debug, Clone, Default)]
pub struct History {
    messages: Vec<ChatMessage>,
    pushed: usize,
}

impl History {
    pub fn new(system_prompt: &str) -> Self {
        Self { messages: vec![ChatMessage::System { content: system_prompt.to_string() }], pushed: 1 }
    }

    pub fn from_messages(messages: Vec<ChatMessage>) -> Self {
        let pushed = messages.len();
        Self { messages, pushed }
    }

    pub fn push(&mut self, message: ChatMessage) {
        self.messages.push(message);
        self.pushed += 1;
    }

    pub fn pushed_count(&self) -> usize {
        self.pushed
    }

    pub fn newest(&self, count: usize) -> &[ChatMessage] {
        let start = self.messages.len().saturating_sub(count);
        &self.messages[start..]
    }

    pub fn messages(&self) -> &[ChatMessage] {
        &self.messages
    }

    pub fn estimated_tokens(&self) -> u32 {
        let bytes: usize = self.messages.iter().map(message_bytes).sum();
        estimate_tokens(bytes)
    }

    pub fn trim_to_fit(&mut self, context_window: u32) {
        let budget = context_window.saturating_sub(DEFAULT_MAX_TOKENS);
        self.shorten_old_tool_results(budget);
        while self.estimated_tokens() > budget && self.drop_oldest_turn() {}
    }

    fn shorten_old_tool_results(&mut self, budget: u32) {
        let protected_from = self.messages.len().saturating_sub(RECENT_MESSAGES_KEPT_WHOLE);
        for index in 0..protected_from {
            if self.estimated_tokens() <= budget {
                return;
            }
            shorten_tool_result(&mut self.messages[index]);
        }
    }

    fn drop_oldest_turn(&mut self) -> bool {
        let Some(last_user) = self.messages.iter().rposition(|message| matches!(message, ChatMessage::User { .. })) else {
            return false;
        };
        let next_user = self.messages[1..last_user]
            .iter()
            .position(|message| matches!(message, ChatMessage::User { .. }))
            .map(|position| position + 1);
        let Some(first_user) = next_user else { return false };
        let turn_end = self.messages[first_user + 1..last_user]
            .iter()
            .position(|message| matches!(message, ChatMessage::User { .. }))
            .map_or(last_user, |position| first_user + 1 + position);
        self.messages.drain(first_user..turn_end);
        true
    }
}

fn shorten_tool_result(message: &mut ChatMessage) {
    let ChatMessage::Tool { content, .. } = message else { return };
    if content.starts_with("[output trimmed") {
        return;
    }
    *content = format!("[output trimmed: {} bytes]", content.len());
}

fn message_bytes(message: &ChatMessage) -> usize {
    match message {
        ChatMessage::System { content } | ChatMessage::User { content } => content.len(),
        ChatMessage::Tool { content, .. } => content.len(),
        ChatMessage::Assistant { content, tool_calls } => {
            let text = content.as_ref().map_or(0, String::len);
            let calls: usize = tool_calls.iter().map(|call| call.name.len() + call.arguments.len()).sum();
            text + calls
        }
    }
}
