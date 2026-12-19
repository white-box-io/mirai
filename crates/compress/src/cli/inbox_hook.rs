//! `mirai-compress inbox-hook`: Claude Code's PostToolUse hook. Gives the agent the messages that arrived
//! while it worked (Mirai writes them to `~/.mirai/inbox/<session id>.json`), then deletes the file.

use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;

pub fn inbox_hook() -> i32 {
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return 0;
    }
    if let Some(reply) = inbox_reply(&input) {
        println!("{reply}");
    }
    0
}

pub fn inbox_reply(input: &str) -> Option<Value> {
    let event: Value = serde_json::from_str(input).ok()?;
    let session_id = event.get("session_id").and_then(Value::as_str).filter(|id| !id.is_empty())?;
    reply_from_file(&paths::inbox_file(session_id))
}

fn reply_from_file(inbox_path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(inbox_path).ok()?;
    std::fs::remove_file(inbox_path).ok()?;
    let blocks: Vec<String> = serde_json::from_str(&text).ok()?;
    if blocks.is_empty() {
        return None;
    }
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PostToolUse",
            "additionalContext": blocks.join("\n\n")
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_inbox(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("mirai-inbox-hook-{}-{name}.json", std::process::id()))
    }

    #[test]
    fn a_waiting_file_becomes_additional_context_and_is_deleted() {
        let path = temp_inbox("waiting");
        std::fs::write(&path, r#"["[Team room, new while you worked]\n- API: hi\nRead them now and adjust your work."]"#).unwrap();
        let reply = reply_from_file(&path).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        assert!(reply["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains("- API: hi"));
        assert!(!path.exists());
    }

    #[test]
    fn no_file_prints_nothing() {
        assert!(reply_from_file(&temp_inbox("missing")).is_none());
        assert!(inbox_reply("not json").is_none());
        assert!(inbox_reply(r#"{"tool_name":"Read"}"#).is_none());
    }
}
