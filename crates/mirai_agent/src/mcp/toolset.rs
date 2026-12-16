//! The MCP tools of one session: every server Mirai sent, their tools under model-safe names, and
//! the calls routed back to the right server.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::client::{McpConnection, McpServerConfig, RemoteTool, RpcError};
use crate::provider::{CancelSignal, ToolSpec};
use crate::tools::{ToolContext, ToolOutput};

/// Model APIs take tool names of letters, digits, `_` and `-`, at most 64 long.
const MAX_NAME_LEN: usize = 64;
const MAX_DESCRIPTION_CHARS: usize = 2000;
const MAX_OUTPUT_BYTES: usize = 30 * 1024;

#[derive(Debug)]
struct ExposedTool {
    server: usize,
    remote_name: String,
    spec: ToolSpec,
}

#[derive(Debug, Default)]
pub struct McpToolSet {
    servers: Vec<McpConnection>,
    tools: Vec<ExposedTool>,
    /// Servers that could not be reached or listed, as "name: reason".
    pub problems: Vec<String>,
}

impl McpToolSet {
    /// Opens each server and lists its tools. A server that fails is noted in `problems` and skipped,
    /// so one broken server never takes the others away.
    pub async fn connect(configs: &[McpServerConfig], cancel: &CancelSignal) -> Self {
        let mut set = Self::default();
        let mut taken: HashSet<String> = HashSet::new();
        for config in configs {
            let connection = McpConnection::new(config.clone());
            let mut cancel = cancel.clone();
            let listed = match connection.open(&mut cancel).await {
                Ok(()) => connection.list_tools(&mut cancel).await,
                Err(error) => Err(error),
            };
            match listed {
                Ok(tools) => {
                    let server = set.servers.len();
                    for tool in tools {
                        let name = exposed_name(&config.name, &tool.name, &taken);
                        taken.insert(name.clone());
                        set.tools.push(ExposedTool { server, remote_name: tool.name.clone(), spec: tool_spec(name, &config.name, &tool) });
                    }
                    set.servers.push(connection);
                }
                Err(RpcError::Cancelled) => break,
                Err(error) => set.problems.push(format!("{}: {error}", config.name)),
            }
        }
        set
    }

    pub fn specs(&self) -> impl Iterator<Item = ToolSpec> + '_ {
        self.tools.iter().map(|tool| tool.spec.clone())
    }

    pub fn tool_count(&self) -> usize {
        self.tools.len()
    }

    pub fn server_count(&self) -> usize {
        self.servers.len()
    }

    /// Runs `name` when it is one of this set's tools; None when it is not.
    pub async fn run(&self, name: &str, args: Value, ctx: &ToolContext) -> Option<ToolOutput> {
        let tool = self.tools.iter().find(|tool| tool.spec.name == name)?;
        let connection = &self.servers[tool.server];
        let mut cancel: CancelSignal = ctx.cancel.clone();
        let arguments = if args.is_object() { args } else { json!({}) };
        Some(match connection.call_tool(&tool.remote_name, arguments, &mut cancel).await {
            Ok(result) => result_output(&result),
            Err(RpcError::Cancelled) => ToolOutput::error("cancelled"),
            Err(error) => ToolOutput::error(format!("MCP server {} failed: {error}", connection.config.name)),
        })
    }
}

fn tool_spec(name: String, server: &str, tool: &RemoteTool) -> ToolSpec {
    let mut description = format!("[MCP server {server}] {}", tool.description.trim());
    if description.chars().count() > MAX_DESCRIPTION_CHARS {
        description = description.chars().take(MAX_DESCRIPTION_CHARS).collect();
    }
    ToolSpec { name, description, parameters_schema: object_schema(&tool.input_schema) }
}

/// The schema as an object schema with `properties`, which every model API accepts.
fn object_schema(schema: &Value) -> Value {
    let mut schema = if schema.is_object() { schema.clone() } else { json!({}) };
    if let Some(object) = schema.as_object_mut() {
        object.entry("type").or_insert_with(|| json!("object"));
        if object.get("type") == Some(&json!("object")) {
            object.entry("properties").or_insert_with(|| json!({}));
        }
    }
    schema
}

fn clean(part: &str) -> String {
    let cleaned: String = part.chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '_' || letter == '-' { letter } else { '_' }).collect();
    if cleaned.is_empty() { "tool".to_string() } else { cleaned }
}

/// `mcp__<server>__<tool>`, cut to 64 and made unique within the session.
pub fn exposed_name(server: &str, tool: &str, taken: &HashSet<String>) -> String {
    let full = format!("mcp__{}__{}", clean(server), clean(tool));
    let base: String = full.chars().take(MAX_NAME_LEN).collect();
    if !taken.contains(&base) {
        return base;
    }
    (2..)
        .map(|number| {
            let suffix = format!("_{number}");
            let kept: String = full.chars().take(MAX_NAME_LEN - suffix.len()).collect();
            format!("{kept}{suffix}")
        })
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or(base)
}

/// MCP's `CallToolResult` as tool output text. Pictures and audio become a short note, since the
/// model gets text only here.
fn result_output(result: &Value) -> ToolOutput {
    let is_error = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
    let mut parts: Vec<String> = Vec::new();
    for item in result.get("content").and_then(Value::as_array).into_iter().flatten() {
        let text_of = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        parts.push(match item.get("type").and_then(Value::as_str) {
            Some("text") => text_of("text"),
            Some("image") => format!("[image, {}]", text_of("mimeType")),
            Some("audio") => format!("[audio, {}]", text_of("mimeType")),
            Some("resource") => {
                let resource = item.get("resource").cloned().unwrap_or_default();
                match resource.get("text").and_then(Value::as_str) {
                    Some(text) => text.to_string(),
                    None => format!("[resource {}]", resource.get("uri").and_then(Value::as_str).unwrap_or_default()),
                }
            }
            Some("resource_link") => format!("[link {} {}]", text_of("name"), text_of("uri")),
            _ => item.to_string(),
        });
    }
    if parts.is_empty()
        && let Some(structured) = result.get("structuredContent")
    {
        parts.push(structured.to_string());
    }
    let mut text = parts.join("\n");
    if text.trim().is_empty() {
        text = "(no output)".to_string();
    }
    if text.len() > MAX_OUTPUT_BYTES {
        let mut end = MAX_OUTPUT_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n[output cut at 30 KB]");
    }
    if is_error { ToolOutput::error(text) } else { ToolOutput::ok(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn names_are_safe_short_and_unique() {
        let mut taken = HashSet::new();
        let first = exposed_name("mirai dev", "list.files", &taken);
        assert_eq!(first, "mcp__mirai_dev__list_files");
        taken.insert(first.clone());
        assert_eq!(exposed_name("mirai dev", "list.files", &taken), "mcp__mirai_dev__list_files_2");
        let long = exposed_name("server", &"x".repeat(100), &HashSet::new());
        assert_eq!(long.len(), 64);
    }

    #[::core::prelude::v1::test]
    fn result_text_joins_content_and_marks_errors() {
        let output = result_output(&json!({ "content": [{ "type": "text", "text": "a" }, { "type": "image", "mimeType": "image/png" }] }));
        assert_eq!(output, ToolOutput::ok("a\n[image, image/png]"));
        let failed = result_output(&json!({ "isError": true, "content": [{ "type": "text", "text": "boom" }] }));
        assert!(failed.is_error);
        assert_eq!(result_output(&json!({ "content": [] })).text, "(no output)");
    }

    #[::core::prelude::v1::test]
    fn schema_always_has_object_properties() {
        assert_eq!(object_schema(&json!(null)), json!({ "type": "object", "properties": {} }));
        let kept = object_schema(&json!({ "type": "object", "properties": { "a": { "type": "string" } } }));
        assert_eq!(kept["properties"]["a"]["type"], "string");
    }
}
