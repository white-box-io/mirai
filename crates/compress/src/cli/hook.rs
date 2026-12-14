use serde_json::{Value, json};
use std::io::Read;

use super::decide::should_rewrite;
use super::quote::shell_quote;

/// Reads Claude Code's PreToolUse JSON from stdin; prints the rewrite for a Bash call, else nothing.
pub fn claude_hook() -> i32 {
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return 0;
    }
    if let Some(reply) = rewrite_reply(&input) {
        println!("{reply}");
    }
    0
}

pub fn rewrite_reply(input: &str) -> Option<Value> {
    let event: Value = serde_json::from_str(input).ok()?;
    if event.get("tool_name").and_then(Value::as_str) != Some("Bash") {
        return None;
    }
    let tool_input = event.get("tool_input")?;
    let command = tool_input.get("command").and_then(Value::as_str)?;
    if !should_rewrite(command) {
        return None;
    }
    let mut updated_input = tool_input.clone();
    updated_input["command"] = json!(format!("mirai-compress run -- {}", shell_quote(command)));
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecisionReason": "Mirai compress",
            "updatedInput": updated_input
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bash_event(command: &str) -> String {
        json!({ "tool_name": "Bash", "tool_input": { "command": command } }).to_string()
    }

    #[test]
    fn bash_command_is_rewritten_and_quoted() {
        let reply = rewrite_reply(&bash_event("echo 'a b'")).unwrap();
        let rewritten = reply["hookSpecificOutput"]["updatedInput"]["command"].as_str().unwrap();
        assert_eq!(rewritten, "mirai-compress run -- 'echo '\\''a b'\\'''");
        assert_eq!(reply["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    }

    #[test]
    fn other_fields_of_the_input_are_kept() {
        let event = json!({ "tool_name": "Bash", "tool_input": { "command": "cargo test", "timeout": 5000 } }).to_string();
        let reply = rewrite_reply(&event).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["updatedInput"]["timeout"], 5000);
    }

    #[test]
    fn other_tools_and_bad_input_pass_through() {
        let read_event = json!({ "tool_name": "Read", "tool_input": { "file_path": "a" } }).to_string();
        assert!(rewrite_reply(&read_event).is_none());
        assert!(rewrite_reply("not json").is_none());
        assert!(rewrite_reply(&bash_event("vim file.txt")).is_none());
    }
}
