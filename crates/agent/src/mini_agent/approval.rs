//! The Kaggle mini worker asks Mirai with `session/request_permission` before it writes, edits or runs
//! a command, like every ACP agent. Mirai answers from the thread's access level, or asks you.

use super::{resolve, tool_kind, tool_title, write_line, Output};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{oneshot, Mutex};

/// Requests sent to Mirai, by id, waiting for the reply message.
pub(super) type Replies = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

/// One tool call to ask about.
pub(super) struct Asked<'a> {
    pub session_id: &'a str,
    pub call_id: &'a str,
    pub tool_name: &'a str,
    pub arguments: &'a Value,
    pub cwd: &'a Path,
}

fn changes_things(tool_name: &str) -> bool {
    matches!(tool_name, "write_file" | "edit_file" | "run_shell")
}

/// Hands a reply from Mirai to the request that waits for it.
pub(super) async fn take_reply(replies: &Replies, message: Value) {
    let Some(id) = message.get("id").and_then(Value::as_u64) else { return };
    if let Some(sender) = replies.lock().await.remove(&id) {
        let _ = sender.send(message);
    }
}

/// None when the tool may run, else what to tell the model.
pub(super) async fn ask(output: &Output, replies: &Replies, asked: &Asked<'_>, cancelled: &AtomicBool) -> Option<String> {
    if !changes_things(asked.tool_name) {
        return None;
    }
    let id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
    let (sender, mut receiver) = oneshot::channel();
    replies.lock().await.insert(id, sender);
    let request = json!({ "jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": permission_params(asked) });
    write_line(output, &request).await;
    let reply = loop {
        tokio::select! {
            reply = &mut receiver => break reply.ok(),
            _ = tokio::time::sleep(Duration::from_millis(200)) => {
                if cancelled.load(Ordering::Relaxed) {
                    break None;
                }
            }
        }
    };
    replies.lock().await.remove(&id);
    refusal(reply.as_ref(), asked.tool_name)
}

/// The tool call with its whole command in rawInput (the title is cut at 120 characters) and its file.
/// "Always" is never remembered here: Mirai is asked every time, so a lower access level applies at once.
fn permission_params(asked: &Asked<'_>) -> Value {
    let path = asked.arguments.get("path").and_then(Value::as_str).map(|path| resolve(asked.cwd, path));
    let locations: Vec<Value> = path.iter().map(|path| json!({ "path": path.display().to_string() })).collect();
    let option = |id: &str, name: &str| json!({ "optionId": id, "kind": id, "name": name });
    json!({
        "sessionId": asked.session_id,
        "toolCall": {
            "toolCallId": asked.call_id, "title": tool_title(asked.tool_name, asked.arguments),
            "kind": tool_kind(asked.tool_name), "rawInput": asked.arguments, "locations": locations
        },
        "options": [option("allow_once", "Allow"), option("allow_always", "Always allow"), option("reject_once", "Deny")],
    })
}

/// A picked "allow…" option allows; anything else refuses; no reply means it did not run.
fn refusal(reply: Option<&Value>, tool_name: &str) -> Option<String> {
    let Some(reply) = reply else {
        return Some(format!("'{tool_name}' did not run: the user did not answer, or the turn was stopped."));
    };
    let outcome = reply.pointer("/result/outcome");
    let picked = outcome.filter(|outcome| outcome.get("outcome").and_then(Value::as_str) == Some("selected"));
    let option_id = picked.and_then(|outcome| outcome.get("optionId")).and_then(Value::as_str).unwrap_or_default();
    if reply.get("error").is_none() && option_id.starts_with("allow") {
        return None;
    }
    if outcome.and_then(|outcome| outcome.get("outcome")).and_then(Value::as_str) == Some("cancelled") {
        return Some(format!("'{tool_name}' did not run: the user did not answer, or the turn was stopped."));
    }
    Some(format!(
        "'{tool_name}' was refused: this thread's access level does not allow it, or the user said no. \
Do not try the same change another way. Say what you wanted to do and why, and let the user decide."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(option_id: &str) -> Value {
        json!({ "id": 1, "result": { "outcome": { "outcome": "selected", "optionId": option_id } } })
    }

    #[test]
    fn only_allow_options_let_a_tool_run() {
        assert!(refusal(Some(&picked("allow_once")), "edit_file").is_none());
        assert!(refusal(Some(&picked("allow_always")), "edit_file").is_none());
        assert!(refusal(Some(&picked("reject_once")), "edit_file").unwrap().contains("refused"));
        assert!(refusal(Some(&json!({ "id": 1, "error": { "message": "x" } })), "run_shell").unwrap().contains("refused"));
        let cancelled = json!({ "id": 1, "result": { "outcome": { "outcome": "cancelled" } } });
        assert!(refusal(Some(&cancelled), "run_shell").unwrap().contains("did not run"));
        assert!(refusal(None, "run_shell").unwrap().contains("did not run"));
    }

    #[test]
    fn params_carry_the_whole_command_and_the_file() {
        let command = format!("git status && del /q {}", "x".repeat(200));
        let arguments = json!({ "command": command });
        let asked = Asked { session_id: "s", call_id: "c", tool_name: "run_shell", arguments: &arguments, cwd: Path::new("C:/work") };
        let params = permission_params(&asked);
        assert_eq!(params["toolCall"]["kind"], "execute");
        assert_eq!(params["toolCall"]["rawInput"]["command"], command.as_str());
        let arguments = json!({ "path": "a.txt", "old_text": "a", "new_text": "b" });
        let asked = Asked { tool_name: "edit_file", arguments: &arguments, ..asked };
        let params = permission_params(&asked);
        assert_eq!(params["toolCall"]["kind"], "edit");
        assert!(params["toolCall"]["locations"][0]["path"].as_str().unwrap().ends_with("a.txt"));
    }

    #[test]
    fn reads_are_never_asked_about() {
        assert!(!changes_things("read_file"));
        assert!(changes_things("write_file") && changes_things("edit_file") && changes_things("run_shell"));
    }
}
