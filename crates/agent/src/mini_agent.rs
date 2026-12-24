//! Kaggle mini worker: a tiny ACP agent inside Mirai (`mirai mini-acp`).
//! Short system prompt, four tools (read, write, edit, shell), no MCP.
//! Talks to the Kaggle OpenAI-style endpoint from opencode.json (`kaggle.rs`).

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

mod approval;

pub const AGENT_ID: &str = "kaggle-mini";
pub const MODEL: &str = "qwen3.8:27b";
const CONTEXT_SIZE: u64 = 131_072;
const MAX_STEPS: usize = 40;
const MAX_TOOL_OUTPUT: usize = 20_000;
const SHELL_TIMEOUT: Duration = Duration::from_secs(300);
const CANCELLED: &str = "cancelled";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const SYSTEM_PROMPT: &str = "You are a coding worker on Windows. Work inside the folder below. \
Use the tools to read, write and edit files and to run cmd.exe commands. Relative paths start at the folder. \
Read a file before you edit it. Do not ask questions. Keep replies short. \
When the task is done, reply with a short summary and stop calling tools.";

/// A web page instead of JSON means the Kaggle tunnel is down.
fn bad_reply_message(text: &str) -> String {
    let trimmed = text.trim_start();
    if trimmed.starts_with('<') {
        return "Kaggle endpoint is down (it answered with a web page). Restart the Kaggle notebook and its tunnel.".to_string();
    }
    format!("bad reply from Kaggle: {}", trimmed.chars().take(300).collect::<String>())
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct Session {
    cwd: PathBuf,
    cancelled: AtomicBool,
    messages: Mutex<Vec<Value>>,
}

type Sessions = Arc<Mutex<HashMap<String, Arc<Session>>>>;
type Output = Arc<Mutex<tokio::io::Stdout>>;

pub async fn run() -> Result<()> {
    let output: Output = Arc::new(Mutex::new(tokio::io::stdout()));
    let sessions: Sessions = Arc::default();
    let replies: approval::Replies = Arc::default();
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        if message.get("method").is_none() {
            approval::take_reply(&replies, message).await;
            continue;
        }
        let (output, sessions, replies) = (output.clone(), sessions.clone(), replies.clone());
        tokio::spawn(async move { handle(message, output, sessions, replies).await });
    }
    Ok(())
}

async fn handle(message: Value, output: Output, sessions: Sessions, replies: approval::Replies) {
    let Some(method) = message.get("method").and_then(Value::as_str).map(String::from) else { return };
    let params = message.get("params").cloned().unwrap_or_default();
    let Some(id) = message.get("id").cloned() else {
        if method == "session/cancel" {
            if let Some(session) = find_session(&params, &sessions).await {
                session.cancelled.store(true, Ordering::Relaxed);
            }
        }
        return;
    };
    let result = match method.as_str() {
        "initialize" => Ok(json!({ "protocolVersion": 1, "agentCapabilities": { "loadSession": false }, "authMethods": [] })),
        "session/new" => Ok(new_session(&params, &sessions).await),
        "session/set_model" => Ok(json!({})),
        "session/prompt" => prompt(&params, &sessions, &output, &replies).await,
        _ => Err(anyhow!("method not found: {method}")),
    };
    let reply = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": error.to_string() } }),
    };
    write_line(&output, &reply).await;
}

async fn find_session(params: &Value, sessions: &Sessions) -> Option<Arc<Session>> {
    let session_id = params.get("sessionId")?.as_str()?;
    sessions.lock().await.get(session_id).cloned()
}

async fn new_session(params: &Value, sessions: &Sessions) -> Value {
    let cwd = PathBuf::from(params.get("cwd").and_then(Value::as_str).unwrap_or("."));
    let session_id = format!("mini-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed));
    let system = format!("{SYSTEM_PROMPT}\nFolder: {}", cwd.display());
    let session = Session { cwd, cancelled: AtomicBool::new(false), messages: Mutex::new(vec![json!({ "role": "system", "content": system })]) };
    sessions.lock().await.insert(session_id.clone(), Arc::new(session));
    json!({
        "sessionId": session_id,
        "models": { "availableModels": [{ "modelId": MODEL, "name": "Qwen3.8 27B (Kaggle)" }], "currentModelId": MODEL }
    })
}

/// One turn: ask the model, run the tools it calls, repeat until it answers without tools.
async fn prompt(params: &Value, sessions: &Sessions, output: &Output, replies: &approval::Replies) -> Result<Value> {
    let session = find_session(params, sessions).await.context("unknown session")?;
    let session_id = params.get("sessionId").and_then(Value::as_str).unwrap_or_default().to_string();
    session.cancelled.store(false, Ordering::Relaxed);
    let text: Vec<&str> = params
        .get("prompt")
        .and_then(Value::as_array)
        .map(|blocks| blocks.iter().filter_map(|block| block.get("text").and_then(Value::as_str)).collect())
        .unwrap_or_default();
    let mut messages = session.messages.lock().await;
    messages.push(json!({ "role": "user", "content": text.join("\n") }));
    let (base_url, api_key) = crate::kaggle::current()?;
    let send = |update: Value| send_update(output, &session_id, update);

    for _ in 0..MAX_STEPS {
        let body = json!({ "model": MODEL, "messages": *messages, "tools": tool_definitions(), "max_tokens": 8192 });
        let reply = match chat(&base_url, &api_key, &body, &session.cancelled).await {
            Ok(reply) => reply,
            Err(_) if session.cancelled.load(Ordering::Relaxed) => return Ok(json!({ "stopReason": "cancelled" })),
            Err(error) => return Err(error),
        };
        if let Some(used) = reply.pointer("/usage/total_tokens").and_then(Value::as_u64) {
            send(json!({ "sessionUpdate": "usage_update", "used": used, "size": CONTEXT_SIZE })).await;
        }
        let message = reply.pointer("/choices/0/message").cloned().context("Kaggle sent no message")?;
        let content = message.get("content").and_then(Value::as_str).unwrap_or_default().to_string();
        if !content.is_empty() {
            send(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": content } })).await;
        }
        let tool_calls = message.get("tool_calls").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut assistant = json!({ "role": "assistant", "content": content });
        if !tool_calls.is_empty() {
            assistant["tool_calls"] = Value::Array(tool_calls.clone());
        }
        messages.push(assistant);
        if tool_calls.is_empty() {
            return Ok(json!({ "stopReason": "end_turn" }));
        }
        for call in &tool_calls {
            let call_id = call.get("id").and_then(Value::as_str).unwrap_or("call").to_string();
            let name = call.pointer("/function/name").and_then(Value::as_str).unwrap_or_default();
            let arguments = tool_arguments(call);
            let path = arguments.get("path").and_then(Value::as_str).map(|path| resolve(&session.cwd, path));
            let locations: Vec<Value> = path.iter().map(|path| json!({ "path": path.display().to_string() })).collect();
            send(json!({
                "sessionUpdate": "tool_call", "toolCallId": call_id, "title": tool_title(name, &arguments),
                "kind": tool_kind(name), "status": "in_progress", "locations": locations
            }))
            .await;
            let asked = approval::Asked { session_id: &session_id, call_id: &call_id, tool_name: name, arguments: &arguments, cwd: &session.cwd };
            let result = match approval::ask(output, replies, &asked, &session.cancelled).await {
                Some(refusal) => Err(anyhow!(refusal)),
                None => run_tool(name, &arguments, &session.cwd, &session.cancelled).await,
            };
            let (status, text, diff) = match result {
                Ok(done) => ("completed", done.text, done.diff),
                Err(error) => ("failed", format!("error: {error}"), None),
            };
            send(json!({
                "sessionUpdate": "tool_call_update", "toolCallId": call_id, "status": status,
                "locations": locations, "content": diff.into_iter().collect::<Vec<Value>>()
            }))
            .await;
            messages.push(json!({ "role": "tool", "tool_call_id": call_id, "content": shorten(&text) }));
            if session.cancelled.load(Ordering::Relaxed) {
                return Ok(json!({ "stopReason": "cancelled" }));
            }
        }
    }
    send(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "\n[mini worker: stopped after 40 steps]" } })).await;
    Ok(json!({ "stopReason": "max_turn_requests" }))
}

/// OpenAI-style chat call through curl.exe. The key goes in a temp header file, never on the command line.
async fn chat(base_url: &str, api_key: &str, body: &Value, cancelled: &AtomicBool) -> Result<Value> {
    let tag = format!("{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed));
    let header_file = std::env::temp_dir().join(format!("mirai-mini-{tag}.h"));
    let body_file = std::env::temp_dir().join(format!("mirai-mini-{tag}.json"));
    std::fs::write(&header_file, format!("Authorization: Bearer {api_key}\nContent-Type: application/json\n"))?;
    std::fs::write(&body_file, serde_json::to_vec(body)?)?;
    let mut command = tokio::process::Command::new("curl.exe");
    command
        .arg("-s")
        .args(["--max-time", "900"])
        .arg("-H")
        .arg(format!("@{}", header_file.display()))
        .arg("--data-binary")
        .arg(format!("@{}", body_file.display()))
        .arg(format!("{base_url}/chat/completions"));
    let result = run_until_cancelled(command, cancelled, Duration::from_secs(960)).await;
    let _ = std::fs::remove_file(&header_file);
    let _ = std::fs::remove_file(&body_file);
    let output = result?;
    let text = String::from_utf8_lossy(&output.stdout);
    let reply: Value = serde_json::from_str(&text).map_err(|_| anyhow!("{}", bad_reply_message(&text)))?;
    if let Some(error) = reply.get("error") {
        bail!("Kaggle error: {error}");
    }
    Ok(reply)
}

/// Runs a hidden child process; kills it on cancel or timeout.
async fn run_until_cancelled(mut command: tokio::process::Command, cancelled: &AtomicBool, timeout: Duration) -> Result<std::process::Output> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let child = command.spawn()?;
    let process_id = child.id();
    let work = child.wait_with_output();
    tokio::pin!(work);
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        tokio::select! {
            result = &mut work => return Ok(result?),
            _ = tokio::time::sleep(Duration::from_millis(200)) => {
                if cancelled.load(Ordering::Relaxed) {
                    kill_process_tree(process_id);
                    bail!(CANCELLED);
                }
                if tokio::time::Instant::now() > deadline {
                    kill_process_tree(process_id);
                    bail!("timed out after {} s", timeout.as_secs());
                }
            }
        }
    }
}

/// Ends the process and everything it started (a shell leaves grandchildren behind otherwise).
fn kill_process_tree(process_id: Option<u32>) {
    if let Some(process_id) = process_id {
        crate::winproc::kill_tree(process_id);
    }
}

fn tool_definitions() -> Value {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": {
            "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required }
        }})
    };
    json!([
        tool("read_file", "Read a text file. Lines come numbered.", json!({
            "path": { "type": "string" },
            "offset": { "type": "integer", "description": "first line, 1-based" },
            "limit": { "type": "integer", "description": "number of lines, default 2000" }
        }), &["path"]),
        tool("write_file", "Create or overwrite a file with the full content.", json!({
            "path": { "type": "string" }, "content": { "type": "string" }
        }), &["path", "content"]),
        tool("edit_file", "Replace one exact piece of text in a file. old_text must appear exactly once.", json!({
            "path": { "type": "string" }, "old_text": { "type": "string" }, "new_text": { "type": "string" }
        }), &["path", "old_text", "new_text"]),
        tool("run_shell", "Run a cmd.exe command in the folder. Returns exit code and output.", json!({
            "command": { "type": "string" }
        }), &["command"]),
    ])
}

/// Arguments come as a JSON string (OpenAI) or an object (some servers).
fn tool_arguments(call: &Value) -> Value {
    match call.pointer("/function/arguments") {
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or_else(|_| json!({})),
        Some(object @ Value::Object(_)) => object.clone(),
        _ => json!({}),
    }
}

fn tool_kind(name: &str) -> &'static str {
    match name {
        "read_file" => "read",
        "write_file" | "edit_file" => "edit",
        "run_shell" => "execute",
        _ => "other",
    }
}

fn tool_title(name: &str, arguments: &Value) -> String {
    let text = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    match name {
        "read_file" => format!("Read {}", text("path")),
        "write_file" => format!("Write {}", text("path")),
        "edit_file" => format!("Edit {}", text("path")),
        "run_shell" => text("command").chars().take(120).collect(),
        other => other.to_string(),
    }
}

struct ToolDone {
    text: String,
    diff: Option<Value>,
}

async fn run_tool(name: &str, arguments: &Value, cwd: &Path, cancelled: &AtomicBool) -> Result<ToolDone> {
    let text = |key: &str| arguments.get(key).and_then(Value::as_str).with_context(|| format!("missing {key}"));
    match name {
        "read_file" => {
            let content = std::fs::read_to_string(resolve(cwd, text("path")?))?;
            let offset = arguments.get("offset").and_then(Value::as_u64).unwrap_or(1).max(1) as usize;
            let limit = arguments.get("limit").and_then(Value::as_u64).unwrap_or(2000) as usize;
            let numbered: Vec<String> =
                content.lines().enumerate().skip(offset - 1).take(limit).map(|(index, line)| format!("{}: {line}", index + 1)).collect();
            Ok(ToolDone { text: numbered.join("\n"), diff: None })
        }
        "write_file" => {
            let path = resolve(cwd, text("path")?);
            let new_text = text("content")?;
            let old_text = std::fs::read_to_string(&path).unwrap_or_default();
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&path, new_text)?;
            Ok(ToolDone { text: format!("wrote {} lines", new_text.lines().count()), diff: Some(file_diff(&path, &old_text, new_text)) })
        }
        "edit_file" => {
            let path = resolve(cwd, text("path")?);
            let (old_piece, new_piece) = (text("old_text")?, text("new_text")?);
            let old_text = std::fs::read_to_string(&path)?;
            match old_text.matches(old_piece).count() {
                0 => bail!("old_text not found in the file; read it again"),
                1 => {}
                count => bail!("old_text found {count} times; add more lines so it is unique"),
            }
            let new_text = old_text.replacen(old_piece, new_piece, 1);
            std::fs::write(&path, &new_text)?;
            Ok(ToolDone { text: "edited".into(), diff: Some(file_diff(&path, &old_text, &new_text)) })
        }
        "run_shell" => {
            let mut command = tokio::process::Command::new("cmd.exe");
            command.args(["/d", "/s", "/c"]).arg(text("command")?).current_dir(cwd);
            let output = run_until_cancelled(command, cancelled, SHELL_TIMEOUT).await?;
            let text = format!(
                "exit code {}\n{}{}",
                output.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            Ok(ToolDone { text, diff: None })
        }
        other => bail!("unknown tool {other}"),
    }
}

fn file_diff(path: &Path, old_text: &str, new_text: &str) -> Value {
    json!({ "type": "diff", "path": path.display().to_string(), "oldText": old_text, "newText": new_text })
}

fn resolve(cwd: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

fn shorten(text: &str) -> String {
    if text.chars().count() <= MAX_TOOL_OUTPUT {
        return text.to_string();
    }
    let kept: String = text.chars().take(MAX_TOOL_OUTPUT).collect();
    format!("{kept}\n[output cut at {MAX_TOOL_OUTPUT} characters]")
}

async fn send_update(output: &Output, session_id: &str, update: Value) {
    write_line(output, &json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": session_id, "update": update } })).await;
}

async fn write_line(output: &Output, message: &Value) {
    let mut line = message.to_string();
    line.push('\n');
    let mut output = output.lock().await;
    let _ = output.write_all(line.as_bytes()).await;
    let _ = output.flush().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_arguments_as_string_or_object() {
        let as_string = json!({ "function": { "arguments": "{\"path\":\"a.txt\"}" } });
        let as_object = json!({ "function": { "arguments": { "path": "a.txt" } } });
        assert_eq!(tool_arguments(&as_string)["path"], "a.txt");
        assert_eq!(tool_arguments(&as_object)["path"], "a.txt");
    }

    #[test]
    fn edit_needs_one_exact_match() {
        let folder = std::env::temp_dir().join(format!("mirai-mini-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "one\ntwo\ntwo\n").unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let cancelled = AtomicBool::new(false);
        let edit = |old: &str| json!({ "path": "a.txt", "old_text": old, "new_text": "three" });
        assert!(runtime.block_on(run_tool("edit_file", &edit("two"), &folder, &cancelled)).is_err());
        assert!(runtime.block_on(run_tool("edit_file", &edit("one"), &folder, &cancelled)).is_ok());
        assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "three\ntwo\ntwo\n");
        let _ = std::fs::remove_dir_all(folder);
    }
}
