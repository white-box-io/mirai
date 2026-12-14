//! The HTTP side: runs on the tokio runtime and hands each tool call to the GPUI main thread.

use crate::driver::Command;
use crate::{screenshot, tools};
use anyhow::{Context, Result};
use mcp_http as http;
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc::UnboundedSender, oneshot};

pub async fn serve(commands: UnboundedSender<Command>) -> Result<()> {
    let port = paths::dev_mcp_port();
    let listener = TcpListener::bind(("127.0.0.1", port)).await.with_context(|| format!("port {port} is busy"))?;
    loop {
        let (stream, _) = listener.accept().await?;
        let commands = commands.clone();
        tokio::spawn(async move {
            let _ = handle_connection(stream, commands).await;
        });
    }
}

async fn handle_connection(mut stream: TcpStream, commands: UnboundedSender<Command>) -> Result<()> {
    let (head, body) = http::read_request(&mut stream).await?;
    let origin = http::header(&head, "origin");
    if origin.is_some_and(|origin| !origin.contains("localhost") && !origin.contains("127.0.0.1")) {
        return http::respond(&mut stream, "403 Forbidden", "").await;
    }
    if !head.starts_with("POST") {
        return http::respond(&mut stream, "405 Method Not Allowed", "").await;
    }
    let Ok(message) = serde_json::from_slice::<Value>(&body) else { return http::respond(&mut stream, "400 Bad Request", "").await };
    let Some(id) = message.get("id").cloned() else { return http::respond(&mut stream, "202 Accepted", "").await };
    let method = message.get("method").and_then(Value::as_str).unwrap_or_default();
    let params = message.get("params").cloned().unwrap_or_default();
    let result = match method {
        "initialize" => json!({
            "protocolVersion": params.get("protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "mirai-dev", "version": "0.1.0" },
            "instructions": "Drives the Mirai window like a person. ui_tree to find ids, then ui_click / ui_type / ui_key; ui_screenshot to look."
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools::tool_list() }),
        "tools/call" => call_tool(&params, &commands).await,
        _ => return http::respond_json(&mut stream, &json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "unknown method" } })).await,
    };
    http::respond_json(&mut stream, &json!({ "jsonrpc": "2.0", "id": id, "result": result })).await
}

async fn call_tool(params: &Value, commands: &UnboundedSender<Command>) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let outcome = if name == "ui_screenshot" { screenshot::take(&args).await } else { ask_main_thread(name, args, commands).await };
    match outcome {
        Ok(value) => json!({ "content": [{ "type": "text", "text": value.to_string() }] }),
        Err(message) => json!({ "content": [{ "type": "text", "text": message }], "isError": true }),
    }
}

async fn ask_main_thread(tool: String, args: Value, commands: &UnboundedSender<Command>) -> Result<Value, String> {
    let (reply, answer) = oneshot::channel();
    commands.send(Command { tool, args, reply }).map_err(|_| "Mirai window is not listening".to_string())?;
    answer.await.map_err(|_| "Mirai window dropped the call".to_string())?
}
