use std::path::Path;

use serde_json::{Value, json};

use crate::turn::TurnUpdate;

const MAX_UI_OUTPUT_BYTES: usize = 2048;

pub fn session_update(update: &TurnUpdate, cwd: &Path, context_window: u32) -> Option<Value> {
    match update {
        TurnUpdate::Text(text) => Some(message_chunk("agent_message_chunk", text)),
        TurnUpdate::Reasoning(text) => Some(message_chunk("agent_thought_chunk", text)),
        TurnUpdate::ToolStarted { id, name, args } => Some(tool_call(id, name, args, cwd)),
        TurnUpdate::ToolFinished { id, output, is_error } => Some(tool_call_update(id, output, *is_error)),
        TurnUpdate::Usage { input, output, .. } => {
            Some(json!({ "sessionUpdate": "usage_update", "used": input + output, "size": context_window }))
        }
        TurnUpdate::Done { .. } | TurnUpdate::Error(_) => None,
    }
}

pub fn message_chunk(kind: &str, text: &str) -> Value {
    json!({ "sessionUpdate": kind, "content": { "type": "text", "text": text } })
}

pub fn tool_call(id: &str, name: &str, args: &Value, cwd: &Path) -> Value {
    json!({
        "sessionUpdate": "tool_call",
        "toolCallId": id,
        "title": tool_title(name, args),
        "kind": tool_kind(name),
        "status": "in_progress",
        "rawInput": args,
        "locations": tool_locations(args, cwd),
    })
}

pub fn tool_call_update(id: &str, output: &str, is_error: bool) -> Value {
    json!({
        "sessionUpdate": "tool_call_update",
        "toolCallId": id,
        "status": if is_error { "failed" } else { "completed" },
        "content": [{ "type": "content", "content": { "type": "text", "text": cut_for_ui(output) } }],
    })
}

fn cut_for_ui(output: &str) -> &str {
    if output.len() <= MAX_UI_OUTPUT_BYTES {
        return output;
    }
    let mut end = MAX_UI_OUTPUT_BYTES;
    while !output.is_char_boundary(end) {
        end -= 1;
    }
    &output[..end]
}

pub fn stop_reason(turn_reason: &str) -> &'static str {
    match turn_reason {
        "cancelled" => "cancelled",
        "max_steps" => "max_turn_requests",
        _ => "end_turn",
    }
}

fn tool_kind(name: &str) -> &'static str {
    match name {
        "read" => "read",
        "write" | "edit" => "edit",
        "grep" | "glob" => "search",
        "shell" => "execute",
        _ => "other",
    }
}

fn text_arg(args: &Value, key: &str) -> String {
    args.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn tool_title(name: &str, args: &Value) -> String {
    match name {
        "read" => format!("Read {}", text_arg(args, "path")),
        "write" => format!("Write {}", text_arg(args, "path")),
        "edit" => format!("Edit {}", text_arg(args, "path")),
        "grep" => format!("Grep {}", text_arg(args, "pattern")),
        "glob" => format!("Glob {}", text_arg(args, "pattern")),
        "shell" => text_arg(args, "command").chars().take(120).collect(),
        other => mcp_title(other).unwrap_or_else(|| other.to_string()),
    }
}

/// `mcp__files__read_file` shows as "files: read_file".
fn mcp_title(name: &str) -> Option<String> {
    let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
    Some(format!("{server}: {tool}"))
}

fn tool_locations(args: &Value, cwd: &Path) -> Vec<Value> {
    let Some(path) = args.get("path").and_then(Value::as_str) else { return Vec::new() };
    let resolved = if Path::new(path).is_absolute() { Path::new(path).to_path_buf() } else { cwd.join(path) };
    vec![json!({ "path": resolved.display().to_string() })]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn text_becomes_agent_chunk() {
        let update = session_update(&TurnUpdate::Text("hi".into()), Path::new("."), 1000).unwrap();
        assert_eq!(update["sessionUpdate"], "agent_message_chunk");
        assert_eq!(update["content"]["text"], "hi");
    }

    #[::core::prelude::v1::test]
    fn tool_start_has_kind_title_and_location() {
        let args = json!({ "path": "a.txt" });
        let update = session_update(&TurnUpdate::ToolStarted { id: "c1".into(), name: "read".into(), args }, Path::new("C:/w"), 1000).unwrap();
        assert_eq!(update["kind"], "read");
        assert_eq!(update["title"], "Read a.txt");
        assert_eq!(update["toolCallId"], "c1");
        assert_eq!(update["rawInput"]["path"], "a.txt");
        assert!(update["locations"][0]["path"].as_str().unwrap().ends_with("a.txt"));
    }

    #[::core::prelude::v1::test]
    fn mcp_tool_title_names_server_and_tool() {
        assert_eq!(tool_title("mcp__files__read_file", &json!({})), "files: read_file");
        assert_eq!(tool_title("custom", &json!({})), "custom");
    }

    #[::core::prelude::v1::test]
    fn reasoning_becomes_thought_chunk() {
        let update = session_update(&TurnUpdate::Reasoning("hmm".into()), Path::new("."), 1000).unwrap();
        assert_eq!(update["sessionUpdate"], "agent_thought_chunk");
        assert_eq!(update["content"]["text"], "hmm");
    }

    #[::core::prelude::v1::test]
    fn long_output_is_cut_to_two_kb() {
        let update = tool_call_update("c1", &"é".repeat(3000), false);
        let text = update["content"][0]["content"]["text"].as_str().unwrap();
        assert!(text.len() <= 2048);
    }

    #[::core::prelude::v1::test]
    fn failed_tool_is_marked_failed() {
        let update = tool_call_update("c1", "boom", true);
        assert_eq!(update["status"], "failed");
    }

    #[::core::prelude::v1::test]
    fn usage_sums_input_and_output() {
        let update = session_update(&TurnUpdate::Usage { input: 10, output: 2, cached: 0 }, Path::new("."), 500).unwrap();
        assert_eq!(update["used"], 12);
        assert_eq!(update["size"], 500);
    }

    #[::core::prelude::v1::test]
    fn stop_reasons_map_to_acp() {
        assert_eq!(stop_reason("max_steps"), "max_turn_requests");
        assert_eq!(stop_reason("cancelled"), "cancelled");
        assert_eq!(stop_reason("end_turn"), "end_turn");
    }
}
