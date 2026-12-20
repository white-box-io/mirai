//! One MCP list for every agent: `~/.mirai/mcp.json` (same shape as Claude Code's `.mcp.json`).
//! stdio servers are started ONCE here and shared by all agents at
//! `http://127.0.0.1:10130/router/<name>`; http servers go to the agents as they are.
//! New sessions read the file, so changes apply without a restart.

use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex};

const CALL_LIMIT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq)]
pub enum ServerKind {
    Stdio { command: String, args: Vec<String>, env: Vec<(String, String)> },
    Http { url: String, headers: Vec<(String, String)> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerEntry {
    pub name: String,
    pub kind: ServerKind,
    pub disabled: bool,
    /// `blockedTools`: hidden from agents and refused if called (e.g. upload tools).
    pub blocked_tools: Vec<String>,
}

pub fn config_path() -> PathBuf {
    paths::mcp_file()
}

/// Every server in the file, enabled or not. A missing file is an empty list.
/// The file is parsed again only when its modified time changes (this runs for every forwarded message).
pub fn load() -> Vec<ServerEntry> {
    load_from(&config_path())
}

type LibraryCache = Option<(PathBuf, Option<SystemTime>, Vec<ServerEntry>)>;

static LIBRARY_CACHE: std::sync::Mutex<LibraryCache> = std::sync::Mutex::new(None);

fn load_from(path: &std::path::Path) -> Vec<ServerEntry> {
    let modified = std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
    let mut cache = LIBRARY_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((cached_path, cached_time, entries)) = cache.as_ref()
        && cached_path == path
        && *cached_time == modified
    {
        return entries.clone();
    }
    let entries = std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()).map(|config| parse(&config)).unwrap_or_default();
    *cache = Some((path.to_path_buf(), modified, entries.clone()));
    entries
}

fn parse(config: &Value) -> Vec<ServerEntry> {
    let Some(servers) = config.get("mcpServers").and_then(Value::as_object) else { return Vec::new() };
    servers
        .iter()
        .filter_map(|(name, server)| {
            let pairs = |key: &str| -> Vec<(String, String)> {
                server
                    .get(key)
                    .and_then(Value::as_object)
                    .map(|map| map.iter().filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string()))).collect())
                    .unwrap_or_default()
            };
            let kind = match server.get("url").and_then(Value::as_str) {
                Some(url) => ServerKind::Http { url: url.to_string(), headers: pairs("headers") },
                None => ServerKind::Stdio {
                    command: server.get("command")?.as_str()?.to_string(),
                    args: server
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|args| args.iter().filter_map(|arg| arg.as_str().map(String::from)).collect())
                        .unwrap_or_default(),
                    env: pairs("env"),
                },
            };
            // Off unless the file says `"disabled": false`: every tool list costs worker context.
            let disabled = server.get("disabled").and_then(Value::as_bool).unwrap_or(true);
            let blocked_tools = server
                .get("blockedTools")
                .and_then(Value::as_array)
                .map(|tools| tools.iter().filter_map(|tool| tool.as_str().map(String::from)).collect())
                .unwrap_or_default();
            Some(ServerEntry { name: name.clone(), kind, disabled, blocked_tools })
        })
        .collect()
}

/// Turn a server on or off in the file (keeps everything else in it as it is).
pub fn set_disabled(name: &str, disabled: bool) -> Result<()> {
    let path = config_path();
    let mut config: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let server = config.pointer_mut(&format!("/mcpServers/{name}")).context("no such server")?;
    server["disabled"] = json!(disabled);
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(&config)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

/// Make the file with an empty list the first time, so there is a place to add servers.
pub fn ensure_config_file() {
    let path = config_path();
    if !path.exists() {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(&path, "{\n  \"mcpServers\": {}\n}\n");
    }
}

/// Where an agent reaches this server. For http servers, secrets in `headers` are resolved.
pub fn endpoint(entry: &ServerEntry) -> (String, Vec<(String, String)>) {
    match &entry.kind {
        ServerKind::Http { url, headers } => (url.clone(), crate::project_mcp::resolve_secrets(headers.clone())),
        ServerKind::Stdio { .. } => (format!("http://127.0.0.1:{}/router/{}", paths::mcp_port(), entry.name), Vec::new()),
    }
}


/// Who a session is for: its Mirai links carry the thread id, so mirai-mcp knows who asks.
#[derive(Clone, Debug, Default)]
pub struct MiraiCaller {
    pub thread_id: Option<String>,
    /// True for a thread you started yourself (no parent thread): it gets the admin tools.
    pub parentless: bool,
}

impl MiraiCaller {
    pub fn thread(thread_id: &str, parentless: bool) -> Self {
        Self { thread_id: Some(thread_id.to_string()), parentless }
    }
}

/// Library servers (Settings → MCP servers) for `cwd` as ACP `mcpServers` entries.
pub fn library_servers(cwd: &str) -> Value {
    acp_entries(&crate::project_mcp::servers_for(cwd), &[])
}

/// `mcpServers` for an ACP `session/new` (http transport), filtered for `cwd`.
pub fn acp_servers(cwd: &str, caller: &MiraiCaller) -> Value {
    acp_entries(&crate::project_mcp::servers_for(cwd), &mirai_urls(cwd, caller))
}

/// ACP `mcpServers` entries: library servers first, then Mirai's own servers.
pub fn acp_entries(library: &[ServerEntry], mirai_urls: &[(&str, String)]) -> Value {
    let mut servers: Vec<Value> = library
        .iter()
        .map(|entry| {
            let (url, headers) = endpoint(entry);
            let headers: Vec<Value> = headers.iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
            json!({ "type": "http", "name": entry.name, "url": url, "headers": headers })
        })
        .collect();
    for (name, url) in mirai_urls {
        servers.push(json!({ "type": "http", "name": name, "url": url, "headers": [] }));
    }
    Value::Array(servers)
}

/// Names in an ACP `mcpServers` list or a Codex `config` override, for log lines.
pub fn server_names(servers: &Value) -> Vec<String> {
    match servers.pointer("/mcp_servers").and_then(Value::as_object) {
        Some(codex_servers) => codex_servers.keys().cloned().collect(),
        None => servers.as_array().into_iter().flatten().filter_map(|server| server["name"].as_str().map(String::from)).collect(),
    }
}

/// Mirai's own servers for a session in `cwd`: the same for every thread, only those holding tools the
/// project allows (project ⋯ → MCP servers), and the admin server only for a thread you started yourself.
pub fn mirai_urls(cwd: &str, caller: &MiraiCaller) -> Vec<(&'static str, String)> {
    let allowed = crate::worker_mirai_tools::allowed_tools_for(cwd, caller.parentless);
    paths::mirai_servers::urls_for(Some(cwd), caller.thread_id.as_deref(), Some(&allowed), caller.parentless)
}

/// Codex `thread/start` config override: `mcp_servers.<name>.url`, filtered for `cwd`.
pub fn codex_config(cwd: &str, caller: &MiraiCaller) -> Option<Value> {
    codex_entries(&crate::project_mcp::servers_for(cwd), &mirai_urls(cwd, caller), &codex_project_server_names(cwd))
}

/// Codex `config` override for these servers; skips names the project's own `.codex/config.toml` defines.
pub fn codex_entries(library: &[ServerEntry], mirai_urls: &[(&str, String)], defined_by_project: &[String]) -> Option<Value> {
    let mut servers: serde_json::Map<String, Value> = library
        .iter()
        .filter(|entry| !defined_by_project.contains(&entry.name))
        .map(|entry| {
            let (url, headers) = endpoint(entry);
            let mut server = json!({ "url": url });
            if !headers.is_empty() {
                server["http_headers"] = Value::Object(headers.into_iter().map(|(name, value)| (name, json!(value))).collect());
            }
            (entry.name.clone(), server)
        })
        .collect();
    for (name, url) in mirai_urls {
        servers.insert(name.to_string(), json!({ "url": url }));
    }
    (!servers.is_empty()).then(|| json!({ "mcp_servers": servers }))
}

/// Server names a project's own `.codex/config.toml` (in `cwd` or a folder above) defines. Codex refuses a
/// session when Mirai adds a `url` to a server the project runs as a command, so Mirai leaves those to it.
pub fn codex_project_server_names(cwd: &str) -> Vec<String> {
    std::path::Path::new(cwd)
        .ancestors()
        .map(|folder| folder.join(".codex").join("config.toml"))
        .chain(user_codex_config_file())
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .flat_map(|text| server_names_in_codex_toml(&text))
        .collect()
}

/// The user's own Codex config (`$CODEX_HOME/config.toml`, else `~/.codex/config.toml`).
fn user_codex_config_file() -> Option<std::path::PathBuf> {
    let codex_home = std::env::var_os("CODEX_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|home| std::path::PathBuf::from(home).join(".codex")))?;
    Some(codex_home.join("config.toml"))
}

/// `[mcp_servers.name]` and `[mcp_servers."name"]` table headers, not their sub-tables such as `.env`.
fn server_names_in_codex_toml(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("[mcp_servers.")?.strip_suffix(']').map(str::to_string))
        .filter_map(|header| match header.strip_prefix('"') {
            Some(quoted) => quoted.strip_suffix('"').filter(|name| !name.contains('"')).map(str::to_string),
            None => (!header.contains('.')).then_some(header),
        })
        .collect()
}

// ---------- the router: shared stdio servers ----------

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

struct StdioServer {
    stdin: Mutex<ChildStdin>,
    pending: Pending,
    next_id: AtomicU64,
    initialize_result: Mutex<Option<Value>>,
    initialized_sent: AtomicBool,
    alive: Arc<AtomicBool>,
    /// Unix seconds of the last forwarded call; used to evict idle servers.
    last_used_secs: AtomicI64,
    _process: Child,
}

fn running_servers() -> &'static Mutex<HashMap<String, Arc<StdioServer>>> {
    static SERVERS: OnceLock<Mutex<HashMap<String, Arc<StdioServer>>>> = OnceLock::new();
    SERVERS.get_or_init(Default::default)
}

/// One JSON-RPC message from an agent to a routed server. None = notification (no reply).
pub async fn forward(name: &str, message: Value) -> Result<Option<Value>> {
    let started = std::time::Instant::now();
    let method = message.get("method").and_then(Value::as_str).unwrap_or_default().to_string();
    let reply = forward_untimed(name, message).await;
    if method == "initialize" || method == "tools/list" {
        crate::timing::log_with("mcp_router", started, "-", name, &method);
    }
    reply
}

async fn forward_untimed(name: &str, message: Value) -> Result<Option<Value>> {
    let (server, blocked_tools) = server_for(name).await?;
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    server.last_used_secs.store(now_secs, Ordering::Relaxed);
    let method = message.get("method").and_then(Value::as_str).unwrap_or_default().to_string();
    let called_tool = message.pointer("/params/name").and_then(Value::as_str).unwrap_or_default();
    if method == "tools/call" && blocked_tools.iter().any(|blocked| blocked == called_tool) {
        let refusal = format!("{called_tool} is blocked for agents in ~/.mirai/mcp.json (blockedTools). Ask the user to do it.");
        return Ok(Some(json!({ "jsonrpc": "2.0", "id": message.get("id").cloned().unwrap_or(Value::Null), "error": { "code": -32001, "message": refusal } })));
    }
    let Some(client_id) = message.get("id").cloned() else {
        // Every agent sends `initialized`; the server only needs it once.
        if method == "notifications/initialized" && server.initialized_sent.swap(true, Ordering::SeqCst) {
            return Ok(None);
        }
        server.write(&message).await?;
        return Ok(None);
    };
    if method == "initialize" {
        let mut cached = server.initialize_result.lock().await;
        if cached.is_none() {
            *cached = Some(server.call(message.clone()).await?);
        }
        let mut reply = cached.clone().unwrap_or_default();
        reply["id"] = client_id;
        return Ok(Some(reply));
    }
    let mut reply = server.call(message).await?;
    reply["id"] = client_id;
    if method == "tools/list" {
        if let Some(tools) = reply.pointer_mut("/result/tools").and_then(Value::as_array_mut) {
            remember_tools(name, tools);
            tools.retain(|tool| !blocked_tools.iter().any(|blocked| Some(blocked.as_str()) == tool.get("name").and_then(Value::as_str)));
        }
    }
    Ok(Some(reply))
}

fn tools_cache_file() -> PathBuf {
    paths::mirai_dir().join("mcp_tools.json")
}

/// The last full tool list each server sent, for the settings page: `{server: [{name, description}]}`.
fn read_tools_cache() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(tools_cache_file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn remember_tools(server_name: &str, tools: &[Value]) {
    let listed: Vec<Value> = tools.iter().map(|tool| json!({ "name": tool.get("name"), "description": tool.get("description") })).collect();
    let mut cache = read_tools_cache();
    if cache.get(server_name) == Some(&Value::Array(listed.clone())) {
        return;
    }
    cache.insert(server_name.to_string(), Value::Array(listed));
    let _ = std::fs::write(tools_cache_file(), serde_json::to_vec_pretty(&cache).unwrap_or_default());
}

/// (name, description) of the tools this server listed last time, blocked ones included. None = never listed.
pub fn cached_tools(server_name: &str) -> Option<Vec<(String, String)>> {
    let tools = read_tools_cache().remove(server_name)?;
    let text_of = |tool: &Value, key: &str| tool.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    Some(tools.as_array()?.iter().map(|tool| (text_of(tool, "name"), text_of(tool, "description"))).collect())
}

/// Starts the server if needed and asks for its tools, so the settings page can show them.
pub async fn refresh_tools(server_name: &str) -> Result<()> {
    forward(server_name, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "mirai-settings", "version": "1" } } })).await?;
    forward(server_name, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;
    forward(server_name, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} })).await?;
    Ok(())
}

/// Hide one tool from agents (`blockedTools`) or show it again.
pub fn set_tool_blocked(server_name: &str, tool: &str, blocked: bool) -> Result<()> {
    let path = config_path();
    let mut config: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let server = config.pointer_mut(&format!("/mcpServers/{server_name}")).context("no such server")?;
    let mut list: Vec<String> = server.get("blockedTools").and_then(Value::as_array).map(|tools| tools.iter().filter_map(|tool| tool.as_str().map(String::from)).collect()).unwrap_or_default();
    list.retain(|name| name != tool);
    if blocked {
        list.push(tool.to_string());
    }
    server["blockedTools"] = json!(list);
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(&config)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

/// The running server (started on first use) and its blocked tools, read fresh from the file.
/// Looks up the name in the full library (all entries), so a project-assigned server starts
/// even when its `disabled` flag is true.
async fn server_for(name: &str) -> Result<(Arc<StdioServer>, Vec<String>)> {
    let entry = load().into_iter().find(|entry| entry.name == name).with_context(|| format!("no MCP server named {name} in the library"))?;
    let mut servers = running_servers().lock().await;
    if let Some(server) = servers.get(name).filter(|server| server.alive.load(Ordering::SeqCst)) {
        return Ok((server.clone(), entry.blocked_tools));
    }
    let ServerKind::Stdio { command, args, env } = &entry.kind else { anyhow::bail!("{name} is an http server; agents use its url directly") };
    let started = StdioServer::start(name, command, args, env);
    if let Err(error) = &started {
        eprintln!("mirai: MCP server {name} did not start: {error:#}");
    }
    let server = Arc::new(started?);
    servers.insert(name.to_string(), server.clone());
    Ok((server, entry.blocked_tools))
}

impl StdioServer {
    fn start(name: &str, command: &str, args: &[String], env: &[(String, String)]) -> Result<Self> {
        // Through cmd so `npx`, `uvx` and other .cmd shims start like they do in a terminal.
        let mut process = Command::new("cmd.exe");
        process
            .arg("/d")
            .arg("/c")
            .arg(command)
            .args(args)
            .envs(crate::project_mcp::resolve_secrets(env.to_vec()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        process.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = process.spawn().with_context(|| format!("start MCP server {command}"))?;
        let stdin = child.stdin.take().context("no stdin")?;
        let stdout = child.stdout.take().context("no stdout")?;
        let pending: Pending = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let server = Self {
            stdin: Mutex::new(stdin),
            pending: pending.clone(),
            next_id: AtomicU64::new(1),
            initialize_result: Mutex::new(None),
            initialized_sent: AtomicBool::new(false),
            alive: alive.clone(),
            last_used_secs: AtomicI64::new(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64),
            _process: child,
        };
        tokio::spawn(read_replies(name.to_string(), stdout, pending, alive));
        Ok(server)
    }

    async fn write(&self, message: &Value) -> Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        let mut stdin = self.stdin.lock().await;
        stdin.write_all(&line).await?;
        stdin.flush().await?;
        Ok(())
    }

    /// Send a request under our own id (agents' ids would clash) and wait for its reply.
    async fn call(&self, mut message: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        message["id"] = json!(id);
        let (reply_sender, reply) = oneshot::channel();
        self.pending.lock().await.insert(id, reply_sender);
        self.write(&message).await?;
        tokio::time::timeout(CALL_LIMIT, reply).await.map_err(|_| anyhow!("MCP server did not answer in time"))?.map_err(|_| anyhow!("MCP server stopped"))
    }
}

async fn read_replies(name: String, stdout: tokio::process::ChildStdout, pending: Pending, alive: Arc<AtomicBool>) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let is_reply = message.get("method").is_none() && (message.get("result").is_some() || message.get("error").is_some());
        if let (true, Some(id)) = (is_reply, message.get("id").and_then(Value::as_u64)) {
            if let Some(waiter) = pending.lock().await.remove(&id) {
                let _ = waiter.send(message);
            }
        }
        // Requests and notifications from the server are not routed back (no agent to send them to).
    }
    alive.store(false, Ordering::SeqCst);
    pending.lock().await.clear();
    eprintln!("mirai: MCP server {name} stopped; the next call starts it again");
}

/// For the settings page: is this stdio server running now? None while the list is busy.
pub fn is_running(name: &str) -> Option<bool> {
    let servers = running_servers().try_lock().ok()?;
    Some(servers.get(name).is_some_and(|server| server.alive.load(Ordering::SeqCst)))
}

/// Settings → Restart: stops the server now; the next agent call starts a fresh one (new connections).
pub fn restart(name: &str) -> Result<()> {
    let mut servers = running_servers().try_lock().map_err(|_| anyhow::anyhow!("the MCP router is busy; try again"))?;
    servers.remove(name);
    Ok(())
}

/// When Mirai quits: drop every running stdio server (dropping the Child ends it; kill_on_drop is set).
pub fn stop_all_servers() {
    if let Ok(mut servers) = running_servers().try_lock() {
        servers.clear();
    }
}

/// Remove and drop stdio servers that have had no calls for longer than `idle`.
/// Dropping the `Child` inside `StdioServer` kills the process (`kill_on_drop` is set).
pub async fn stop_idle_servers(idle: Duration) {
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let idle_secs = idle.as_secs() as i64;
    let mut servers = running_servers().lock().await;
    servers.retain(|_name, server| {
        let last = server.last_used_secs.load(Ordering::Relaxed);
        now_secs - last < idle_secs
    });
}

#[cfg(test)]
#[path = "mcp_router_list_tests.rs"]
mod list_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_is_cached_until_the_file_time_changes() {
        let folder = std::env::temp_dir().join(format!("mirai-router-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("mcp.json");
        std::fs::write(&path, r#"{"mcpServers":{"one":{"command":"x"}}}"#).unwrap();
        assert_eq!(load_from(&path).len(), 1);
        std::fs::write(&path, r#"{"mcpServers":{"one":{"command":"x"},"two":{"command":"y"}}}"#).unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        assert_eq!(load_from(&path).len(), 2);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn codex_toml_server_names_skip_sub_tables() {
        let text = "[mcp_servers.\"mysql-mcp\"]\ncommand = \"node\"\n[mcp_servers.browser]\n[mcp_servers.browser.env]\nA = \"b\"\n[profiles.x]";
        assert_eq!(server_names_in_codex_toml(text), vec!["mysql-mcp".to_string(), "browser".to_string()]);
    }

    #[test]
    fn reads_claude_code_format() {
        let config = json!({ "mcpServers": {
            "files": { "command": "npx", "args": ["-y", "server"], "env": { "KEY": "1" } },
            "web": { "type": "http", "url": "http://localhost:9/mcp", "headers": { "A": "b" }, "disabled": true }
        }});
        let entries = parse(&config);
        assert_eq!(entries.len(), 2);
        let files = entries.iter().find(|entry| entry.name == "files").unwrap();
        assert_eq!(files.kind, ServerKind::Stdio { command: "npx".into(), args: vec!["-y".into(), "server".into()], env: vec![("KEY".into(), "1".into())] });
        let web = entries.iter().find(|entry| entry.name == "web").unwrap();
        assert!(web.disabled);
        assert!(files.disabled, "servers are off unless turned on");
        assert_eq!(endpoint(files).0, format!("http://127.0.0.1:{}/router/files", paths::mcp_port()));
        assert_eq!(endpoint(web).0, "http://localhost:9/mcp");
    }
}
