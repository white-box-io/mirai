use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters_schema: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ChatMessage {
    System { content: String },
    User { content: String },
    Assistant { content: Option<String>, tool_calls: Vec<ToolCall> },
    Tool { tool_call_id: String, content: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    TextDelta(String),
    ReasoningDelta(String),
    ToolCallDone(ToolCall),
    Usage { input: u64, output: u64, cached: u64 },
    Finished { reason: String },
}

impl ChatMessage {
    pub fn to_json(&self) -> Value {
        match self {
            ChatMessage::System { content } => json!({"role": "system", "content": content}),
            ChatMessage::User { content } => json!({"role": "user", "content": content}),
            ChatMessage::Assistant { content, tool_calls } => assistant_json(content, tool_calls),
            ChatMessage::Tool { tool_call_id, content } => {
                json!({"role": "tool", "tool_call_id": tool_call_id, "content": content})
            }
        }
    }
}

fn assistant_json(content: &Option<String>, tool_calls: &[ToolCall]) -> Value {
    let mut message = json!({"role": "assistant", "content": content});
    if !tool_calls.is_empty() {
        message["tool_calls"] = tool_calls.iter().map(tool_call_json).collect();
    }
    message
}

fn tool_call_json(call: &ToolCall) -> Value {
    json!({
        "id": call.id,
        "type": "function",
        "function": {"name": call.name, "arguments": call.arguments},
    })
}

impl ToolSpec {
    pub fn to_json(&self) -> Value {
        json!({
            "type": "function",
            "function": {
                "name": self.name,
                "description": self.description,
                "parameters": self.parameters_schema,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn assistant_with_tool_calls_serializes_function_shape() {
        let message = ChatMessage::Assistant {
            content: None,
            tool_calls: vec![ToolCall { id: "call_1".into(), name: "read".into(), arguments: "{}".into() }],
        };
        let value = message.to_json();
        assert_eq!(value["tool_calls"][0]["function"]["name"], "read");
        assert_eq!(value["tool_calls"][0]["type"], "function");
        assert!(value["content"].is_null());
    }

    #[::core::prelude::v1::test]
    fn assistant_without_tool_calls_has_no_tool_calls_key() {
        let message = ChatMessage::Assistant { content: Some("hi".into()), tool_calls: vec![] };
        assert!(message.to_json().get("tool_calls").is_none());
    }

    #[::core::prelude::v1::test]
    fn tool_message_carries_call_id() {
        let message = ChatMessage::Tool { tool_call_id: "call_9".into(), content: "ok".into() };
        assert_eq!(message.to_json()["tool_call_id"], "call_9");
    }
}
