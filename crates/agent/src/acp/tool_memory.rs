//! What each running tool call said about itself. A permission request often names only the call,
//! so its kind, command and files come from the earlier update.

use super::*;

const REMEMBERED_FIELDS: &[&str] = &["kind", "title", "rawInput", "locations", "content"];

#[derive(Default)]
pub(super) struct ToolMemory {
    calls: std::sync::Mutex<HashMap<(String, String), serde_json::Map<String, Value>>>,
}

impl ToolMemory {
    /// Takes in one `session/update` body.
    pub(super) fn remember(&self, session_id: &str, update: &Value) {
        if !matches!(update.get("sessionUpdate").and_then(Value::as_str), Some("tool_call" | "tool_call_update")) {
            return;
        }
        let Some(tool_call_id) = update.get("toolCallId").and_then(Value::as_str) else { return };
        let key = (session_id.to_string(), tool_call_id.to_string());
        let mut calls = self.calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if matches!(update.get("status").and_then(Value::as_str), Some("completed" | "failed")) {
            calls.remove(&key);
            return;
        }
        let call = calls.entry(key).or_default();
        for &field in REMEMBERED_FIELDS {
            if let Some(value) = update.get(field).filter(|value| !value.is_null()) {
                call.insert(field.to_string(), value.clone());
            }
        }
    }

    /// The request's tool call, filled in with what was said before.
    pub(super) fn complete(&self, session_id: &str, tool_call: &Value) -> Value {
        let tool_call_id = tool_call.get("toolCallId").and_then(Value::as_str).unwrap_or_default();
        let calls = self.calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut complete = calls.get(&(session_id.to_string(), tool_call_id.to_string())).cloned().unwrap_or_default();
        for (field, value) in tool_call.as_object().into_iter().flatten() {
            if !value.is_null() {
                complete.insert(field.clone(), value.clone());
            }
        }
        Value::Object(complete)
    }
}
