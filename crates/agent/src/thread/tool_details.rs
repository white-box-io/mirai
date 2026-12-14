//! What a tool call was given and what it returned, read from ACP `tool_call` / `tool_call_update`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Stored output per call; the rest is cut so a huge result never slows the chat.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolDetails {
    pub input: String,
    pub output: String,
}

impl ToolDetails {
    pub fn is_empty(&self) -> bool {
        self.input.is_empty() && self.output.is_empty()
    }

    /// Takes what one update carries; a field the update lacks stays as it was.
    pub fn merge_update(&mut self, update: &Value) {
        let input = input_text(update);
        if !input.is_empty() {
            self.input = input;
        }
        let output = output_text(update);
        if !output.is_empty() {
            self.output = cap_output(output);
        }
    }
}

pub fn details_of(update: &Value) -> ToolDetails {
    let mut details = ToolDetails::default();
    details.merge_update(update);
    details
}

/// The shell command line, the path of a file tool, or the pretty JSON of the raw input.
pub fn input_text(update: &Value) -> String {
    let Some(raw_input) = update.get("rawInput").filter(|value| !value.is_null()) else { return String::new() };
    if let Some(text) = raw_input.as_str() {
        return text.to_string();
    }
    if let Some(command) = raw_input.get("command") {
        match command {
            Value::String(line) => return line.clone(),
            Value::Array(parts) => return parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
            _ => {}
        }
    }
    for key in ["path", "file_path", "filePath"] {
        if let Some(path) = raw_input.get(key).and_then(Value::as_str) {
            return path.to_string();
        }
    }
    serde_json::to_string_pretty(raw_input).unwrap_or_default()
}

/// Raw output, then text and diff blocks of `content`.
pub fn output_text(update: &Value) -> String {
    let mut parts: Vec<String> = Vec::new();
    match update.get("rawOutput") {
        Some(Value::String(text)) => parts.push(text.clone()),
        Some(Value::Null) | None => {}
        Some(other) => parts.push(readable_json_output(other)),
    }
    if parts.iter().all(|part| part.is_empty()) {
        if let Some(blocks) = update.get("content").and_then(Value::as_array) {
            parts.extend(blocks.iter().filter_map(block_text));
        }
    }
    parts.retain(|part| !part.is_empty());
    parts.join("\n")
}

const TEXT_FIELDS: [&str; 5] = ["output", "text", "content", "result", "stdout"];

/// The real text of a JSON output with real newlines; other small fields follow as compact JSON.
fn readable_json_output(value: &Value) -> String {
    let Some(object) = value.as_object() else {
        return serde_json::to_string_pretty(value).unwrap_or_default();
    };
    let text_field = TEXT_FIELDS.iter().copied().find(|name| object.get(*name).is_some_and(Value::is_string));
    let Some(text_field) = text_field else {
        return serde_json::to_string_pretty(value).unwrap_or_default();
    };
    let text = object.get(text_field).and_then(Value::as_str).unwrap_or_default();
    let rest: serde_json::Map<String, Value> = object.iter().filter(|(name, _)| name.as_str() != text_field).map(|(name, field)| (name.clone(), field.clone())).collect();
    if rest.is_empty() {
        return text.to_string();
    }
    format!("{text}\n\n{}", Value::Object(rest))
}

fn block_text(block: &Value) -> Option<String> {
    match block.get("type").and_then(Value::as_str)? {
        "content" => block.pointer("/content/text").and_then(Value::as_str).map(String::from),
        "text" => block.get("text").and_then(Value::as_str).map(String::from),
        "diff" => {
            let path = block.get("path").and_then(Value::as_str).unwrap_or_default();
            let new_text = block.get("newText").and_then(Value::as_str).unwrap_or_default();
            Some(format!("{path}\n{new_text}"))
        }
        _ => None,
    }
}

/// Cuts the text to `MAX_OUTPUT_BYTES` at a character boundary.
pub fn cap_output(mut text: String) -> String {
    if text.len() <= MAX_OUTPUT_BYTES {
        return text;
    }
    let mut cut = MAX_OUTPUT_BYTES;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text.truncate(cut);
    text.push_str("\n... output cut at 64 KB");
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[::core::prelude::v1::test]
    fn shell_input_is_the_command_line() {
        assert_eq!(input_text(&json!({ "rawInput": { "command": "cargo check" } })), "cargo check");
        assert_eq!(input_text(&json!({ "rawInput": { "command": ["ls", "-la"] } })), "ls -la");
    }

    #[::core::prelude::v1::test]
    fn file_input_is_the_path() {
        assert_eq!(input_text(&json!({ "rawInput": { "path": "src/a.rs", "content": "x" } })), "src/a.rs");
    }

    #[::core::prelude::v1::test]
    fn other_input_is_pretty_json() {
        assert!(input_text(&json!({ "rawInput": { "query": "x" } })).contains("\n  \"query\""));
        assert_eq!(input_text(&json!({ "title": "no input" })), "");
    }

    #[::core::prelude::v1::test]
    fn output_reads_raw_output_then_content() {
        assert_eq!(output_text(&json!({ "rawOutput": "done" })), "done");
        let update = json!({ "content": [{ "type": "content", "content": { "type": "text", "text": "hello" } }, { "type": "diff", "path": "a.rs", "newText": "fn a() {}" }] });
        assert_eq!(output_text(&update), "hello\na.rs\nfn a() {}");
    }

    #[::core::prelude::v1::test]
    fn json_output_shows_its_text_field_as_is() {
        let update = json!({ "rawOutput": { "output": "a\\b\nline", "metadata": { "truncated": true } } });
        assert_eq!(output_text(&update), "a\\b\nline\n\n{\"metadata\":{\"truncated\":true}}");
        assert_eq!(output_text(&json!({ "rawOutput": { "stdout": "ok\n" } })), "ok\n");
        assert!(output_text(&json!({ "rawOutput": { "count": 2 } })).contains("\"count\": 2"));
    }

    #[::core::prelude::v1::test]
    fn output_is_capped_on_a_char_boundary() {
        let capped = cap_output("é".repeat(MAX_OUTPUT_BYTES));
        assert!(capped.len() < MAX_OUTPUT_BYTES + 64);
        assert!(capped.ends_with("cut at 64 KB"));
    }

    #[::core::prelude::v1::test]
    fn update_without_output_keeps_the_old_output() {
        let mut details = details_of(&json!({ "rawInput": { "command": "ls" } }));
        details.merge_update(&json!({ "rawOutput": "a\nb" }));
        details.merge_update(&json!({ "status": "completed" }));
        assert_eq!((details.input.as_str(), details.output.as_str()), ("ls", "a\nb"));
    }
}
