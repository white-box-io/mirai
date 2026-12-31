//! mirai-mcp: MCP server (streamable HTTP, JSON replies only) on 127.0.0.1:10130.
//! `/mcp` and `/mcp/<mysql|office|memory|admin>` control Mirai, one tool family each (see `paths::mirai_servers`).
//! `/router/<name>` forwards workers to shared stdio MCP servers (see `agent::mcp_router`).
//! Tiny on purpose: one POST endpoint, no framework.

mod brain_tools;
mod browser;
mod context_tools;
mod memory_tools;
mod todo_tools;
mod office_tools;
mod scope;
mod tools;

use anyhow::{Context, Result};
use hub::HubHandle;
use mcp_http as http;
use paths::mirai_servers;
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};

pub use tools::{run_tool, tool_list};

pub const INSTRUCTIONS: &str = "Mirai's tools. Hand work to worker agents: agent_pick -> task_start (owns = files it may change) -> \
thread_wait -> thread_diff -> review_fix. projects_* and settings_* manage Mirai. Ask the user when unsure.";

/// For a thread another thread started: only what it needs to start, wait and report.
const CHILD_INSTRUCTIONS: &str = "Mirai tools. Sub-tasks: task_start -> thread_wait -> thread_read / thread_diff -> review_fix. \
Ask the user or the thread that started you when unsure.";

pub async fn serve(hub: HubHandle) -> Result<()> {
    let listener = bind_with_retries(paths::mcp_port()).await?;
    eprintln!("mirai-mcp: listening on 127.0.0.1:{}", paths::mcp_port());
    tokio::spawn(idle_stop_loop());
    loop {
        // One failed accept (e.g. out of sockets for a moment) must not end the server for every worker.
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                eprintln!("mirai-mcp: accept failed: {error}");
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            }
        };
        let hub = hub.clone();
        tokio::spawn(async move {
            let _ = handle_connection(stream, hub).await;
        });
    }
}

const BIND_ATTEMPTS: u32 = 15;

/// The port can stay busy for a few seconds after a restart (old Mirai still closing): try again
/// for ~30 s, logging each try, instead of leaving every worker without Mirai's tools.
async fn bind_with_retries(port: u16) -> Result<TcpListener> {
    let mut last_error = None;
    for attempt in 1..=BIND_ATTEMPTS {
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => return Ok(listener),
            Err(error) => {
                eprintln!("mirai-mcp: port {port} busy (try {attempt}/{BIND_ATTEMPTS}): {error}");
                last_error = Some(error);
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
    }
    Err(last_error.expect("at least one attempt")).with_context(|| format!("port {port} stayed busy; workers get no Mirai MCP tools"))
}

async fn idle_stop_loop() {
    let idle = std::time::Duration::from_secs(600); // 10 minutes
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
    loop {
        interval.tick().await;
        agent::mcp_router::stop_idle_servers(idle).await;
    }
}

/// A second `mirai <folder or file>` while Mirai runs: queue the path for the window, then wake it with a
/// harmless hub call (the window reads the queue each time the hub changes).
async fn open_from_command_line(stream: &mut TcpStream, hub: &HubHandle, message: &Value) -> Result<()> {
    // `{"uri": "mirai://<extension>/…"}`: a browser handed an extension's sign-in back to a second mirai.exe.
    if let Some(uri) = message.get("uri").and_then(Value::as_str) {
        let Some(link) = paths::open_uri::app_link(uri) else {
            return http::respond(stream, "400 Bad Request", "").await;
        };
        paths::open_uri::push(link);
        hub.send(hub::HubCall::Project(hub::ProjectCall::List));
        return http::respond_json(stream, &json!({ "queued": true })).await;
    }
    let Some(path) = message.get("path").and_then(Value::as_str).map(std::path::PathBuf::from) else {
        return http::respond(stream, "400 Bad Request", "").await;
    };
    if !path.is_absolute() || !path.exists() {
        return http::respond(stream, "404 Not Found", "").await;
    }
    paths::open_request::push(path);
    hub.send(hub::HubCall::Project(hub::ProjectCall::List));
    http::respond_json(stream, &json!({ "queued": true })).await
}

async fn handle_connection(mut stream: TcpStream, hub: HubHandle) -> Result<()> {
    let (head, body) = http::read_request(&mut stream).await?;
    let request_line = head.lines().next().unwrap_or_default();
    let origin = http::header(&head, "origin");
    // Browsers on other sites must not drive local agents (DNS rebinding).
    if let Some(refused) = origin.filter(|origin| !is_local_origin(origin)) {
        eprintln!("mirai-mcp: refused a request with Origin {refused}");
        return http::respond(&mut stream, "403 Forbidden", "").await;
    }
    if !request_line.starts_with("POST") {
        return http::respond(&mut stream, "405 Method Not Allowed", "").await;
    }
    let message: Value = match serde_json::from_slice(&body) {
        Ok(message) => message,
        Err(_) => return http::respond(&mut stream, "400 Bad Request", "").await,
    };
    let path = request_line.split_whitespace().nth(1).unwrap_or("/");
    if path == "/open" {
        return open_from_command_line(&mut stream, &hub, &message).await;
    }
    if let Some(server_name) = path.strip_prefix("/router/") {
        return route(&mut stream, server_name.trim_end_matches('/'), message).await;
    }
    let Some(server_path) = mirai_servers::path_of_request(path) else { return http::respond(&mut stream, "404 Not Found", "").await };
    let server = mirai_servers::SERVERS.iter().find(|server| server.path == server_path).expect("path_of_request names a known server");
    let project_scope = paths::scope::from_request_path(path);
    let caller_thread = paths::scope::thread_from_request_path(path);
    let Some(id) = message.get("id").cloned() else {
        return http::respond(&mut stream, "202 Accepted", "").await; // notification
    };
    let method = message.get("method").and_then(Value::as_str).unwrap_or_default();
    let mut params = message.get("params").cloned().unwrap_or_default();
    let needs_access = method == "tools/list" || method == "tools/call";
    let from_leader = mirai_servers::is_leader_request(path);
    let access = if needs_access && !from_leader { Access::of(&hub, project_scope.as_deref(), caller_thread.as_deref()).await } else { Access::unrestricted() };
    let is_upload = params.get("name").and_then(Value::as_str) == Some("office_upload");
    if let Some(arguments) = params.get_mut("arguments").and_then(Value::as_object_mut).filter(|_| is_upload) {
        let asked_by = if access.parentless { "A thread you started" } else { "A worker thread" };
        arguments.insert("asked_by".into(), json!(asked_by));
        // The asking thread's chat shows the plan as a card. Set here, never taken from the agent.
        match caller_thread.as_deref() {
            Some(thread) => arguments.insert("asked_by_thread".into(), json!(thread)),
            None => arguments.remove("asked_by_thread"),
        };
    }
    let reply = match method {
        "initialize" => {
            let started_by_a_thread = !tools::caller_is_parentless(&hub, caller_thread.as_deref()).await;
            json!({
                "protocolVersion": params.get("protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": server.name, "version": env!("CARGO_PKG_VERSION") },
                "instructions": instructions(server, started_by_a_thread)
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": listed_tools(server.path, &access) }),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            if mirai_servers::server_of(tool_name) != server.path {
                wrong_server_refusal(tool_name)
            } else if !access.may_use(tool_name) {
                tool_refusal(&params)
            } else {
                tools::call_tool(&hub, &params, project_scope.as_deref(), caller_thread.as_deref()).await
            }
        }
        _ => return http::respond_json(&mut stream, &json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "unknown method" } })).await,
    };
    http::respond_json(&mut stream, &json!({ "jsonrpc": "2.0", "id": id, "result": reply })).await
}

/// True only for `http(s)://localhost`, `127.0.0.1` or `[::1]`, with or without a port.
fn is_local_origin(origin: &str) -> bool {
    let Some(rest) = origin.trim().strip_prefix("http://").or_else(|| origin.trim().strip_prefix("https://")) else { return false };
    let authority = rest.trim_end_matches('/');
    let (host, port) = match authority.strip_prefix('[') {
        Some(inside_brackets) => match inside_brackets.split_once(']') {
            Some((address, after)) => (format!("[{address}]"), after.strip_prefix(':').unwrap_or(after)),
            None => return false,
        },
        None => match authority.split_once(':') {
            Some((host, port)) => (host.to_string(), port),
            None => (authority.to_string(), ""),
        },
    };
    let port_is_valid = port.chars().all(|digit| digit.is_ascii_digit());
    port_is_valid && matches!(host.to_ascii_lowercase().as_str(), "localhost" | "127.0.0.1" | "[::1]")
}

/// A thread started by another thread gets the short text: fewer tokens in every worker session.
fn instructions(server: &mirai_servers::MiraiServer, started_by_a_thread: bool) -> String {
    if server.path.is_empty() {
        return if started_by_a_thread { CHILD_INSTRUCTIONS } else { INSTRUCTIONS }.to_string();
    }
    if server.path == "brain" {
        return if agent::context_prefs::brain_enabled() { project_brain::tools::INSTRUCTIONS.to_string() } else { "The project brain is switched off in Mirai's settings. Work with your own search and file tools.".to_string() };
    }
    if started_by_a_thread {
        return format!("Mirai's {} tools.", server.detail);
    }
    format!("Mirai's {} tools. The other Mirai servers: {}.", server.detail, mirai_servers::SERVERS.iter().filter(|other| other.name != server.name).map(|other| other.name).collect::<Vec<_>>().join(", "))
}

/// What one caller may do on mirai-mcp: the project's tool groups, and the admin tools only for a thread
/// you started yourself (no parent thread). A request without a thread id counts as yours.
struct Access {
    parentless: bool,
    /// None = every tool (no project scope).
    allowed_tools: Option<Vec<&'static str>>,
}

impl Access {
    fn unrestricted() -> Self {
        Self { parentless: true, allowed_tools: None }
    }

    async fn of(hub: &HubHandle, folder: Option<&str>, caller_thread: Option<&str>) -> Self {
        let parentless = tools::caller_is_parentless(hub, caller_thread).await;
        Self { parentless, allowed_tools: folder.map(|folder| agent::worker_mirai_tools::allowed_tools_for(folder, parentless)) }
    }

    fn may_use(&self, tool: &str) -> bool {
        if mirai_servers::server_of(tool) == ADMIN_SERVER_PATH {
            return self.parentless;
        }
        self.allowed_tools.as_ref().is_none_or(|allowed| allowed.contains(&tool))
    }
}

const ADMIN_SERVER_PATH: &str = "admin";

fn listed_tools(server_path: &str, access: &Access) -> Vec<Value> {
    let all = tool_list().as_array().cloned().unwrap_or_default();
    all.into_iter()
        .filter(|tool| {
            let name = tool.get("name").and_then(Value::as_str).unwrap_or_default();
            mirai_servers::server_of(name) == server_path && access.may_use(name)
        })
        .collect()
}

fn wrong_server_refusal(tool_name: &str) -> Value {
    let owner = mirai_servers::SERVERS.iter().find(|server| server.path == mirai_servers::server_of(tool_name)).map(|server| server.name).unwrap_or("mirai");
    let text = format!("{tool_name} lives on the {owner} MCP server, not this one.");
    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
}

fn tool_refusal(params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let text = format!("{name} is not allowed for this thread (project ⋯ → MCP servers → Mirai tools; settings and rule edits only for threads the user started). Ask the user or the thread that started you.");
    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
}

#[cfg(test)]
mod origin_tests {
    use super::is_local_origin;

    #[test]
    fn only_exact_local_hosts_are_allowed() {
        for allowed in ["http://localhost", "http://localhost:3000", "https://127.0.0.1:10130", "http://[::1]", "http://[::1]:8080", "http://LOCALHOST:1"] {
            assert!(is_local_origin(allowed), "{allowed}");
        }
        for refused in ["http://localhost.evil.com", "http://evil.com/localhost", "http://127.0.0.1.evil.com", "http://localhost@evil.com", "http://localhost:80@evil.com", "null", "http://evil.com?x=localhost", "ftp://localhost", "localhost", "http://[::1]x", "http://[::2]"] {
            assert!(!is_local_origin(refused), "{refused}");
        }
    }
}

/// A worker talking to a shared stdio MCP server.
async fn route(stream: &mut TcpStream, server_name: &str, message: Value) -> Result<()> {
    let client_id = message.get("id").cloned();
    match agent::mcp_router::forward(server_name, message).await {
        Ok(Some(reply)) => http::respond_json(stream, &reply).await,
        Ok(None) => http::respond(stream, "202 Accepted", "").await,
        Err(error) => match client_id {
            Some(id) => http::respond_json(stream, &json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": error.to_string() } })).await,
            None => http::respond(stream, "502 Bad Gateway", "").await,
        },
    }
}
