//! One MCP server over Streamable HTTP: initialize, list tools, call a tool.
//! A reply can come as plain JSON or as an event stream; both are read.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use serde_json::{Value, json};

use super::http::{self, HttpError, Reply};
use crate::provider::CancelSignal;

const PROTOCOL_VERSION: &str = "2025-06-18";
const SETUP_TIME: Duration = Duration::from_secs(20);
const CALL_TIME: Duration = Duration::from_secs(600);
const MAX_LIST_PAGES: usize = 20;

/// One entry of ACP `mcpServers` (http transport). Mirai sends its shared pool this way: the router at
/// 127.0.0.1:10130 for servers it runs, and http library servers directly.
#[derive(Debug, Clone, PartialEq)]
pub struct McpServerConfig {
    pub name: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

/// The http servers in ACP `session/new` or `session/load` params. A stdio entry is skipped with a log
/// line: this agent says it takes http only, so Mirai sends none.
pub fn servers_from_params(params: &Value) -> Vec<McpServerConfig> {
    let Some(list) = params.get("mcpServers").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|entry| {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("server");
            let kind = entry.get("type").and_then(Value::as_str).unwrap_or("stdio");
            let url = entry.get("url").and_then(Value::as_str);
            let (true, Some(url)) = (kind == "http", url) else {
                eprintln!("mirai-agent: skips MCP server {name}: only http servers are supported");
                return None;
            };
            let headers = entry
                .get("headers")
                .and_then(Value::as_array)
                .map(|headers| {
                    headers
                        .iter()
                        .filter_map(|header| Some((header.get("name")?.as_str()?.to_string(), header.get("value")?.as_str()?.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            Some(McpServerConfig { name: name.to_string(), url: url.to_string(), headers })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct RemoteTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RpcError {
    Cancelled,
    /// The server forgot our session (HTTP 404) or nothing answered: open again, then retry once.
    Gone(String),
    Failed(String),
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RpcError::Cancelled => write!(formatter, "cancelled"),
            RpcError::Gone(message) | RpcError::Failed(message) => write!(formatter, "{message}"),
        }
    }
}

#[derive(Debug)]
pub struct McpConnection {
    pub config: McpServerConfig,
    session_id: RefCell<Option<String>>,
    protocol: RefCell<String>,
    next_id: Cell<u64>,
}

impl McpConnection {
    pub fn new(config: McpServerConfig) -> Self {
        Self { config, session_id: RefCell::new(None), protocol: RefCell::new(PROTOCOL_VERSION.to_string()), next_id: Cell::new(1) }
    }

    pub async fn open(&self, cancel: &mut CancelSignal) -> Result<(), RpcError> {
        *self.session_id.borrow_mut() = None;
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "mirai-agent", "version": env!("CARGO_PKG_VERSION") }
        });
        let (result, reply) = self.request_with_reply("initialize", params, SETUP_TIME, cancel).await?;
        if let Some(session_id) = reply.header("mcp-session-id") {
            *self.session_id.borrow_mut() = Some(session_id.to_string());
        }
        if let Some(version) = result.get("protocolVersion").and_then(Value::as_str) {
            *self.protocol.borrow_mut() = version.to_string();
        }
        self.notify("notifications/initialized", cancel).await
    }

    pub async fn list_tools(&self, cancel: &mut CancelSignal) -> Result<Vec<RemoteTool>, RpcError> {
        let mut tools = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_LIST_PAGES {
            let params = match &cursor {
                Some(cursor) => json!({ "cursor": cursor }),
                None => json!({}),
            };
            let result = self.request("tools/list", params, SETUP_TIME, cancel).await?;
            tools.extend(result.get("tools").and_then(Value::as_array).into_iter().flatten().filter_map(remote_tool));
            cursor = result.get("nextCursor").and_then(Value::as_str).filter(|next| !next.is_empty()).map(String::from);
            if cursor.is_none() {
                break;
            }
        }
        Ok(tools)
    }

    /// Runs a tool and returns MCP's `CallToolResult`. A forgotten session or a restarted pool is opened
    /// again and the call sent once more; a call that timed out or failed is never sent twice.
    pub async fn call_tool(&self, name: &str, arguments: Value, cancel: &mut CancelSignal) -> Result<Value, RpcError> {
        let params = json!({ "name": name, "arguments": arguments });
        match self.request("tools/call", params.clone(), CALL_TIME, cancel).await {
            Err(RpcError::Gone(_)) => {
                self.open(cancel).await?;
                self.request("tools/call", params, CALL_TIME, cancel).await
            }
            other => other,
        }
    }

    async fn request(&self, method: &str, params: Value, max_time: Duration, cancel: &mut CancelSignal) -> Result<Value, RpcError> {
        self.request_with_reply(method, params, max_time, cancel).await.map(|(result, _)| result)
    }

    async fn request_with_reply(
        &self,
        method: &str,
        params: Value,
        max_time: Duration,
        cancel: &mut CancelSignal,
    ) -> Result<(Value, Reply), RpcError> {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
        let complete = |reply: &Reply| reply.is_event_stream() && find_response(&reply.body, id).is_some();
        let reply = self.post(&body, method == "initialize", max_time, cancel, complete).await?;
        if !(200..300).contains(&reply.status) {
            return Err(status_error(&reply, self.session_id.borrow().is_some()));
        }
        let message = if reply.is_event_stream() {
            find_response(&reply.body, id).ok_or_else(|| RpcError::Failed(format!("no answer to {method} in the event stream")))?
        } else {
            serde_json::from_str::<Value>(&reply.body).map_err(|error| RpcError::Failed(format!("{method} answer is not JSON: {error}")))?
        };
        if let Some(error) = message.get("error") {
            let text = error.get("message").and_then(Value::as_str).map(String::from).unwrap_or_else(|| error.to_string());
            return Err(RpcError::Failed(format!("{method} failed: {text}")));
        }
        Ok((message.get("result").cloned().unwrap_or(Value::Null), reply))
    }

    async fn notify(&self, method: &str, cancel: &mut CancelSignal) -> Result<(), RpcError> {
        let body = json!({ "jsonrpc": "2.0", "method": method }).to_string();
        let reply = self.post(&body, false, SETUP_TIME, cancel, |_| true).await?;
        if (200..300).contains(&reply.status) { Ok(()) } else { Err(status_error(&reply, self.session_id.borrow().is_some())) }
    }

    async fn post(
        &self,
        body: &str,
        first: bool,
        max_time: Duration,
        cancel: &mut CancelSignal,
        complete: impl Fn(&Reply) -> bool,
    ) -> Result<Reply, RpcError> {
        let mut headers = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Accept".to_string(), "application/json, text/event-stream".to_string()),
        ];
        if !first {
            headers.push(("MCP-Protocol-Version".to_string(), self.protocol.borrow().clone()));
        }
        if let Some(session_id) = self.session_id.borrow().as_ref() {
            headers.push(("Mcp-Session-Id".to_string(), session_id.clone()));
        }
        headers.extend(self.config.headers.iter().cloned());
        http::post(&self.config.url, &headers, body, max_time, cancel, complete).await.map_err(|error| match error {
            HttpError::Cancelled => RpcError::Cancelled,
            HttpError::NoConnection(message) => RpcError::Gone(message),
            HttpError::Failed(message) => RpcError::Failed(message),
        })
    }
}

fn status_error(reply: &Reply, had_session: bool) -> RpcError {
    let body: String = reply.body.trim().chars().take(300).collect();
    let message = format!("HTTP {}: {body}", reply.status);
    if reply.status == 404 && had_session { RpcError::Gone(message) } else { RpcError::Failed(message) }
}

fn remote_tool(entry: &Value) -> Option<RemoteTool> {
    let name = entry.get("name").and_then(Value::as_str)?.to_string();
    let description = entry.get("description").and_then(Value::as_str).unwrap_or_default().to_string();
    let input_schema = entry.get("inputSchema").cloned().unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
    Some(RemoteTool { name, description, input_schema })
}

/// The JSON-RPC answer with this `id` in an event stream (`data:` lines of each event, joined).
pub fn find_response(stream: &str, id: u64) -> Option<Value> {
    let normalized = stream.replace("\r\n", "\n");
    normalized.split("\n\n").find_map(|event| {
        let data: Vec<&str> = event
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(|data| data.strip_prefix(' ').unwrap_or(data))
            .collect();
        if data.is_empty() {
            return None;
        }
        let message: Value = serde_json::from_str(&data.join("\n")).ok()?;
        let candidates = match message {
            Value::Array(items) => items,
            single => vec![single],
        };
        candidates.into_iter().find(|candidate| {
            let same_id = candidate.get("id").is_some_and(|value| value.as_u64() == Some(id) || value.as_str() == Some(&id.to_string()));
            same_id && (candidate.get("result").is_some() || candidate.get("error").is_some())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reads_http_servers_and_skips_stdio() {
        let params = json!({ "mcpServers": [
            { "type": "http", "name": "files", "url": "http://127.0.0.1:10130/router/files", "headers": [{ "name": "A", "value": "b" }] },
            { "name": "local", "command": "npx", "args": [] }
        ]});
        let servers = servers_from_params(&params);
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].name, "files");
        assert_eq!(servers[0].headers, vec![("A".to_string(), "b".to_string())]);
        assert!(servers_from_params(&json!({})).is_empty());
    }

    #[::core::prelude::v1::test]
    fn finds_answer_in_event_stream() {
        let stream = "event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\r\n\r\nevent: message\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"ok\":true}}\r\n\r\n";
        assert_eq!(find_response(stream, 3).unwrap()["result"]["ok"], true);
        assert!(find_response(stream, 4).is_none());
    }

    #[::core::prelude::v1::test]
    fn missing_schema_becomes_empty_object() {
        let tool = remote_tool(&json!({ "name": "ping" })).unwrap();
        assert_eq!(tool.input_schema["type"], "object");
        assert!(remote_tool(&json!({ "description": "no name" })).is_none());
    }
}
