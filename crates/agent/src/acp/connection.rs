use super::*;

/// One message to send. `model` and `effort` are used by Codex, which takes them per turn.
#[derive(Default)]
pub struct TurnInput<'a> {
    pub text: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub attachments: &'a [Attachment],
}

impl<'a> TurnInput<'a> {
    pub fn text(text: &'a str) -> Self {
        Self { text, ..Self::default() }
    }
}

const INTERRUPT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const RESUME_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

pub(super) type PendingReplies = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>;
/// Codex turns end with a notification, not a reply: thread id -> who waits for the end.
pub(super) type TurnWaiters = Arc<Mutex<HashMap<String, oneshot::Sender<String>>>>;
/// Codex needs the turn id to interrupt: thread id -> running turn id.
pub(super) type RunningTurns = Arc<Mutex<HashMap<String, String>>>;

pub(super) type AgentInput = Box<dyn AsyncWrite + Send + Unpin>;
pub(super) type AgentOutput = Box<dyn AsyncRead + Send + Unpin>;

/// Keeps the agent process alive; dropping it stops the process.
pub(super) enum ProcessKeeper {
    Child(Child),
    OtherUser(#[allow(dead_code)] runas::ProcessHandle),
}

pub struct AcpConnection {
    pub pid: u32,
    pub(super) protocol: Protocol,
    stdin: Arc<Mutex<AgentInput>>,
    pending: PendingReplies,
    turn_waiters: TurnWaiters,
    pub(super) running_turns: RunningTurns,
    next_id: AtomicU64,
    process: std::sync::Mutex<Option<ProcessKeeper>>,
    /// The agent said it can use MCP servers over http (ACP `mcpCapabilities.http`).
    http_mcp: std::sync::atomic::AtomicBool,
    /// Whether the agent declares session resume support.
    supports_resume: std::sync::atomic::AtomicBool,
    /// Whether an ACP agent takes messages during a turn (`_session/steering`).
    pub(super) supports_steering: std::sync::atomic::AtomicBool,
    /// Session id -> its folder.
    pub(super) session_folders: std::sync::Mutex<HashMap<String, String>>,
    /// Antigravity accounts run as their own Windows user and read MCP servers only from that user's config.
    windows_user: Option<String>,
    /// Channels waiting for a UI answer to a permission request: (session_id, request_id) -> sender.
    permission_answers: Arc<Mutex<HashMap<(String, u64), oneshot::Sender<PermissionAnswer>>>>,
    /// Set by the reader when the agent's output ended: new requests fail at once.
    exited: Arc<std::sync::atomic::AtomicBool>,
    /// Where problems go that the pool keeps as the account's recent logs.
    events: mpsc::UnboundedSender<AgentEvent>,
    /// Codex `model/list` answer, kept so later sessions on this process skip the request.
    codex_model_list: std::sync::Mutex<Option<Value>>,
}

const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(30);
const OPEN_SESSION_TIMEOUT: Duration = Duration::from_secs(60);

/// A request the agent did not answer in time.
#[derive(Debug)]
pub struct RequestTimedOut(pub String);

impl std::fmt::Display for RequestTimedOut {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::error::Error for RequestTimedOut {}

fn timeout_error(method: &str, limit: Duration) -> anyhow::Error {
    anyhow::Error::new(RequestTimedOut(format!("the agent did not answer {method} in {} s", limit.as_secs())))
}

/// Start the agent process: as a child of ours, or as its own Windows user (Antigravity).
pub(super) fn start_process(spec: &AgentSpec) -> Result<(u32, AgentInput, AgentOutput, AgentOutput, ProcessKeeper)> {
    if let Some(user_name) = &spec.windows_user {
        let home = std::path::PathBuf::from(crate::profile_folder::profile_folder(user_name));
        let args: Vec<&str> = spec.args.iter().map(String::as_str).collect();
        let child = runas::spawn(user_name, std::path::Path::new(&spec.command), &args, &home)?;
        return Ok((
            child.pid,
            Box::new(tokio::fs::File::from_std(child.stdin)),
            Box::new(tokio::fs::File::from_std(child.stdout)),
            Box::new(tokio::fs::File::from_std(child.stderr)),
            ProcessKeeper::OtherUser(child.process),
        ));
    }
    let mut command = Command::new(&spec.command);
    command
        .args(&spec.args)
        // A Claude this agent runs connects to Mirai's editor, not a VS Code that happens to be open (`paths::ide`).
        .envs(paths::ide::agent_env())
        .envs(spec.environment.iter().cloned())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = command.spawn().with_context(|| format!("start {}", spec.command))?;
    let pid = child.id().context("agent has no pid")?;
    let stdin: AgentInput = Box::new(child.stdin.take().context("no stdin")?);
    let stdout: AgentOutput = Box::new(child.stdout.take().context("no stdout")?);
    let stderr: AgentOutput = Box::new(child.stderr.take().context("no stderr")?);
    Ok((pid, stdin, stdout, stderr, ProcessKeeper::Child(child)))
}

/// Claude Code's first turn waits for every MCP server it knows, including the ones in the user's own
/// Claude config (a broken one held the first reply for 25 s). Mirai hands over its own list, so only that one runs.
/// Other agents ignore the `_meta` key.
pub(super) fn only_mirai_mcp_servers() -> Value {
    json!({ "claudeCode": { "options": { "strictMcpConfig": true } } })
}

impl AcpConnection {
    pub async fn spawn(spec: &AgentSpec, events: mpsc::UnboundedSender<AgentEvent>) -> Result<Self> {
        let (pid, stdin, stdout, stderr, process) = start_process(spec)?;
        let stdin = Arc::new(Mutex::new(stdin));
        let reader = Reader {
            exited: Arc::default(),
            protocol: spec.protocol,
            pending: Arc::default(),
            turn_waiters: Arc::default(),
            running_turns: Arc::default(),
            stdin: stdin.clone(),
            events: events.clone(),
            tool_memory: Default::default(),
            permission_answers: Arc::default(),
        };
        let connection = Self {
            pid,
            protocol: spec.protocol,
            stdin,
            pending: reader.pending.clone(),
            turn_waiters: reader.turn_waiters.clone(),
            running_turns: reader.running_turns.clone(),
            next_id: AtomicU64::new(1),
            process: std::sync::Mutex::new(Some(process)),
            http_mcp: Default::default(),
            supports_resume: Default::default(),
            supports_steering: Default::default(),
            session_folders: Default::default(),
            windows_user: spec.windows_user.clone(),
            permission_answers: reader.permission_answers.clone(),
            exited: reader.exited.clone(),
            events: events.clone(),
            codex_model_list: Default::default(),
        };
        tokio::spawn(reader.run(stdout));
        tokio::spawn(read_logs(stderr, events));
        Ok(connection)
    }

    /// Stop the agent process now. The pool sees it exit and starts it again.
    pub fn kill(&self) {
        match self.process.lock().unwrap().take() {
            Some(ProcessKeeper::Child(mut child)) => {
                let _ = child.start_kill();
            }
            // Dropping the handle terminates an other-user (Antigravity) process.
            Some(ProcessKeeper::OtherUser(handle)) => drop(handle),
            None => {}
        }
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        self.request_within(method, params, None).await
    }

    /// Like `request`, but gives up after `limit` with a `RequestTimedOut` error.
    pub async fn request_within(&self, method: &str, params: Value, limit: Option<Duration>) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply_sender, reply) = oneshot::channel();
        self.pending.lock().await.insert(id, reply_sender);
        // After the insert: the reader sets `exited` before it drains the map, so no request is left waiting.
        if self.exited.load(Ordering::SeqCst) {
            self.pending.lock().await.remove(&id);
            return Err(anyhow!("agent exited before {method}"));
        }
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(error) = write_line(&self.stdin, &message).await {
            self.pending.lock().await.remove(&id);
            return Err(error);
        }
        let answer = async {
            match reply.await {
                Ok(outcome) => outcome,
                Err(_) => Err(anyhow!("agent closed before answering {method}")),
            }
        };
        let Some(limit) = limit else { return answer.await };
        match tokio::time::timeout(limit, answer).await {
            Ok(outcome) => outcome,
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(timeout_error(method, limit))
            }
        }
    }

    fn log_problem(&self, text: String) {
        let _ = self.events.send(AgentEvent::Log(format!("mirai: {text}")));
    }

    async fn notify(&self, method: &str, params: Value) -> Result<()> {
        write_line(&self.stdin, &json!({ "jsonrpc": "2.0", "method": method, "params": params })).await
    }

    /// A hung agent is killed, so the pool's normal exit handling runs.
    pub async fn initialize(&self) -> Result<Value> {
        let outcome = self.initialize_requests().await;
        if matches!(&outcome, Err(error) if error.is::<RequestTimedOut>()) {
            self.kill();
        }
        outcome
    }

    async fn initialize_requests(&self) -> Result<Value> {
        let client_info = json!({ "name": "mirai", "title": "Mirai", "version": env!("CARGO_PKG_VERSION") });
        match self.protocol {
            Protocol::Acp => {
                let reply = self
                    .request_within(
                        "initialize",
                        json!({
                            "protocolVersion": 1,
                            "clientCapabilities": {
                                "fs": { "readTextFile": true, "writeTextFile": true },
                                "terminal": false,
                                "session": {
                                    "prompt": { "image": {}, "embeddedContext": {} }
                                }
                            },
                            "clientInfo": client_info
                        }),
                        Some(INITIALIZE_TIMEOUT),
                    )
                    .await?;
                let http_mcp = reply.pointer("/agentCapabilities/mcpCapabilities/http").and_then(Value::as_bool) == Some(true);
                self.http_mcp.store(http_mcp, Ordering::Relaxed);
                let has_resume = reply.pointer("/agentCapabilities/session/resume").is_some()
                    || reply.pointer("/agentCapabilities/session/load").is_some();
                self.supports_resume.store(has_resume, Ordering::Relaxed);
                self.supports_steering.store(advertises_steering(&reply), Ordering::Relaxed);
                Ok(reply)
            }
            Protocol::Codex => {
                let reply = self.request_within("initialize", json!({ "clientInfo": client_info, "capabilities": null }), Some(INITIALIZE_TIMEOUT)).await?;
                self.notify("initialized", json!({})).await?;
                Ok(reply)
            }
        }
    }

    /// A session no thread owns (probes, borrowing a model list): no thread id in its Mirai links.
    pub async fn new_session(&self, cwd: &str) -> Result<SessionInfo> {
        self.new_session_as(cwd, &MiraiCaller::default()).await
    }

    /// A session for one thread: its Mirai links carry the thread id. An Antigravity account reads one shared
    /// config file, so there the links are scoped by project only (see `agy_worker_config`).
    pub async fn new_session_as(&self, cwd: &str, caller: &MiraiCaller) -> Result<SessionInfo> {
        if let Some(windows_user) = self.windows_user.clone() {
            let session_folder = cwd.to_string();
            let written = tokio::task::spawn_blocking(move || crate::agy_worker_config::write_for_session(&windows_user, &session_folder)).await;
            if let Ok(Err(error)) = written {
                eprintln!("mirai: {error:#}");
            }
        }
        // Shared MCP servers (mcp_router.rs); only for agents that speak MCP over http.
        let mcp_servers = self.session_mcp_servers(cwd, caller);
        let started = std::time::Instant::now();
        let detail = format!("mcp_servers=[{}]", self.server_names_for_log(&mcp_servers, cwd, caller).join(","));
        let info = self.new_session_with_servers(cwd, mcp_servers, caller).await;
        crate::timing::log_with("new_session", started, caller.thread_id.as_deref().unwrap_or("-"), &format!("{:?}", self.protocol), &detail);
        info
    }

    /// ACP `mcpServers` for a session. An agent without http MCP gets none: say so in the log, never silently.
    /// Antigravity accounts get theirs through their config file instead (`agy_worker_config`).
    fn session_mcp_servers(&self, cwd: &str, caller: &MiraiCaller) -> Value {
        if self.http_mcp.load(Ordering::Relaxed) {
            return crate::mcp_router::acp_servers(cwd, caller);
        }
        if self.protocol == Protocol::Acp && self.windows_user.is_none() {
            eprintln!("mirai: agent pid {} does not offer http MCP; its session gets no shared MCP servers", self.pid);
        }
        json!([])
    }

    /// The servers a session really gets, for the timing log: Codex gets them in `thread/start`, Antigravity in its file.
    fn server_names_for_log(&self, acp_servers: &Value, cwd: &str, caller: &MiraiCaller) -> Vec<String> {
        if self.protocol == Protocol::Codex {
            return crate::mcp_router::codex_config(cwd, caller).map(|config| crate::mcp_router::server_names(&config)).unwrap_or_default();
        }
        if self.windows_user.is_some() {
            return vec!["agy-config-file".to_string()];
        }
        crate::mcp_router::server_names(acp_servers)
    }

    /// Sessions the agent stored for `cwd` (Claude Code: the ones the terminal and VS Code made too), newest first.
    pub async fn list_sessions(&self, cwd: &str) -> Result<Vec<StoredSession>> {
        if self.protocol != Protocol::Acp {
            return Ok(Vec::new());
        }
        let reply = self.request("session/list", json!({ "cwd": cwd })).await?;
        Ok(parse_stored_sessions(&reply))
    }

    /// Reopens a stored session; the agent replays its history as `session/update`s before answering.
    pub async fn load_session(&self, session_id: &str, cwd: &str, caller: &MiraiCaller) -> Result<SessionInfo> {
        if self.protocol != Protocol::Acp {
            return Err(anyhow!("loading a stored session needs ACP"));
        }
        let mcp_servers = self.session_mcp_servers(cwd, caller);
        let params = json!({ "sessionId": session_id, "cwd": cwd, "mcpServers": mcp_servers, "_meta": only_mirai_mcp_servers() });
        paths::ide::note_folder(cwd);
        let reply = self.request_within("session/load", params, Some(OPEN_SESSION_TIMEOUT)).await?;
        let mut info = acp_session_info(&reply);
        info.session_id = session_id.to_string();
        self.remember_session_folder(session_id, cwd);
        Ok(info)
    }

    /// Like `new_session`, with the MCP server list given (ACP `mcpServers` shape).
    pub async fn new_session_with_servers(&self, cwd: &str, mcp_servers: Value, caller: &MiraiCaller) -> Result<SessionInfo> {
        // Before the agent starts Claude: the window adds this project to the folders Claude matches editors by.
        paths::ide::note_folder(cwd);
        match self.protocol {
            Protocol::Acp => {
                let params = json!({ "cwd": cwd, "mcpServers": mcp_servers, "_meta": only_mirai_mcp_servers() });
                let reply = self.request_within("session/new", params, Some(OPEN_SESSION_TIMEOUT)).await?;
                let info = acp_session_info(&reply);
                self.remember_session_folder(&info.session_id, cwd);
                Ok(info)
            }
            Protocol::Codex => {
                let mut params = json!({ "cwd": cwd, "approvalPolicy": "never", "sandbox": "danger-full-access" });
                if let Some(config) = crate::mcp_router::codex_config(cwd, caller) {
                    params["config"] = config;
                }
                let (started, listed) = tokio::join!(self.request_within("thread/start", params, Some(OPEN_SESSION_TIMEOUT)), self.codex_model_list());
                let reply = started?;
                let models = listed.as_ref().map(codex_models).unwrap_or_default();
                let current_model = reply.get("model").and_then(Value::as_str).map(String::from);
                // Each model has its own levels (gpt-6-luna: none … max, no "minimal"); the fixed list is the fallback.
                let efforts = listed.as_ref().and_then(|listed| codex_efforts(listed, current_model.as_deref()?)).unwrap_or_else(|| CODEX_EFFORTS.iter().map(|effort| effort.to_string()).collect());
                let session_id = reply.pointer("/thread/id").and_then(Value::as_str).context("no thread id")?.to_string();
                self.remember_session_folder(&session_id, cwd);
                Ok(SessionInfo {
                    session_id,
                    current_model,
                    models,
                    efforts,
                    current_effort: reply.get("reasoningEffort").and_then(Value::as_str).map(String::from),
                    ..SessionInfo::default()
                })
            }
        }
    }


    /// Codex's model list: asked once per process; a failure is logged and the session still opens without it.
    async fn codex_model_list(&self) -> Option<Value> {
        if let Some(listed) = self.codex_model_list.lock().unwrap().clone() {
            return Some(listed);
        }
        match self.request_within("model/list", json!({}), Some(OPEN_SESSION_TIMEOUT)).await {
            Ok(listed) => {
                *self.codex_model_list.lock().unwrap() = Some(listed.clone());
                Some(listed)
            }
            Err(error) => {
                self.log_problem(format!("model/list failed: {error}"));
                None
            }
        }
    }

    /// Runs one turn to the end. Returns the stop reason.
    pub async fn prompt(&self, session_id: &str, turn: TurnInput<'_>) -> Result<String> {
        match self.protocol {
            Protocol::Acp => {
                let mut blocks = vec![json!({ "type": "text", "text": turn.text })];
                blocks.extend(attachments::acp_blocks(turn.attachments));
                let reply = self.request("session/prompt", json!({ "sessionId": session_id, "prompt": blocks })).await?;
                Ok(reply.get("stopReason").and_then(Value::as_str).unwrap_or("end_turn").to_string())
            }
            Protocol::Codex => {
                let (done_sender, done) = oneshot::channel();
                self.turn_waiters.lock().await.insert(session_id.to_string(), done_sender);
                let outcome = async {
                    let mut input = vec![json!({ "type": "text", "text": turn.text, "text_elements": [] })];
                    input.extend(attachments::codex_inputs(turn.attachments));
                    let policy = crate::access::session_access(session_id).codex_approval_policy();
                    let mut params = json!({ "threadId": session_id, "input": input, "approvalPolicy": policy });
                    if let Some(model) = turn.model {
                        params["model"] = json!(model);
                    }
                    if let Some(effort) = turn.effort {
                        params["effort"] = json!(effort);
                    }
                    let reply = self.request("turn/start", params).await?;
                    if let Some(turn_id) = reply.pointer("/turn/id").and_then(Value::as_str) {
                        self.running_turns.lock().await.insert(session_id.to_string(), turn_id.to_string());
                    }
                    done.await.map_err(|_| anyhow!("codex closed during the turn")).map_err(anyhow::Error::from)
                }
                .await;
                self.running_turns.lock().await.remove(session_id);
                self.turn_waiters.lock().await.remove(session_id);
                outcome
            }
        }
    }

    /// Change model. ACP: session/set_model, or a config option when the agent lists models that way.
    /// Codex: the model goes with the next turn instead.
    pub async fn set_model(&self, session_id: &str, model_id: &str, config_id: Option<&str>) -> Result<()> {
        match (self.protocol, config_id) {
            (Protocol::Codex, _) => Ok(()),
            (Protocol::Acp, Some(config_id)) => self.set_config_option(session_id, config_id, model_id).await,
            (Protocol::Acp, None) => {
                self.request("session/set_model", json!({ "sessionId": session_id, "modelId": model_id })).await?;
                Ok(())
            }
        }
    }

    pub async fn set_config_option(&self, session_id: &str, config_id: &str, value: &str) -> Result<()> {
        self.request("session/set_config_option", json!({ "sessionId": session_id, "configId": config_id, "value": value })).await?;
        Ok(())
    }

    /// The account's quota, when the agent can tell (Codex only). None for other agents.
    pub async fn quota(&self) -> Result<Option<crate::quota::Quota>> {
        if self.protocol != Protocol::Codex {
            return Ok(None);
        }
        let reply = self.request("account/rateLimits/read", json!({})).await?;
        Ok(crate::quota::parse_codex(&reply))
    }

    /// Kiro's credits, from its `_kiro/account/getUsage` extension method.
    pub async fn kiro_quota(&self) -> Result<Option<crate::quota::Quota>> {
        let reply = self.request("_kiro/account/getUsage", json!({})).await?;
        Ok(crate::quota_kiro::parse_kiro(&reply))
    }

    pub async fn cancel(&self, session_id: &str) -> Result<()> {
        self.cancel_pending_permissions(session_id).await;
        match self.protocol {
            Protocol::Acp => self.notify("session/cancel", json!({ "sessionId": session_id })).await,
            Protocol::Codex => {
                let turn_id = self.running_turns.lock().await.get(session_id).cloned();
                if let Some(turn_id) = turn_id {
                    let interrupt = self.request("turn/interrupt", json!({ "threadId": session_id, "turnId": turn_id }));
                    tokio::time::timeout(INTERRUPT_TIMEOUT, interrupt).await.map_err(|_| anyhow!("Codex did not answer the interrupt within 10 s"))??;
                }
                Ok(())
            }
        }
    }

    /// Answers every open permission prompt of the session as cancelled, so none stays waiting.
    async fn cancel_pending_permissions(&self, session_id: &str) {
        let mut answers = self.permission_answers.lock().await;
        let open_keys: Vec<(String, u64)> = answers.keys().filter(|(session, _)| session == session_id).cloned().collect();
        for key in open_keys {
            if let Some(sender) = answers.remove(&key) {
                let _ = sender.send(PermissionAnswer::Cancelled);
            }
        }
    }

    /// Set session mode (ACP `session/set_mode`). Falls back to `session/set_config_option`
    /// with the mode config id when available.
    pub async fn set_mode(&self, session_id: &str, mode_id: &str, mode_config_id: Option<&str>) -> Result<()> {
        if self.protocol != Protocol::Acp {
            return Ok(());
        }
        if let Some(config_id) = mode_config_id {
            self.set_config_option(session_id, config_id, mode_id).await
        } else {
            self.request(
                "session/set_mode",
                json!({ "sessionId": session_id, "modeId": mode_id }),
            )
            .await?;
            Ok(())
        }
    }

    /// Drops everything kept for a closed or replaced session.
    pub async fn forget_session(&self, session_id: &str) {
        crate::access::forget_session_access(session_id);
        self.forget_session_folder(session_id);
        self.cancel_pending_permissions(session_id).await;
        self.running_turns.lock().await.remove(session_id);
        self.turn_waiters.lock().await.remove(session_id);
    }

    /// Answer a pending permission request.
    /// Call with the session_id and the JSON-RPC request id from the PermissionRequest event.
    pub async fn answer_permission(&self, session_id: &str, request_id: u64, answer: PermissionAnswer) {
        let key = (session_id.to_string(), request_id);
        if let Some(sender) = self.permission_answers.lock().await.remove(&key) {
            let _ = sender.send(answer);
        }
    }

    /// Resume a previous session (ACP `session/resume`).
    /// Returns the session info if the agent supports resume.
    pub async fn resume_session(&self, session_id: &str, cwd: &str) -> Result<SessionInfo> {
        if self.protocol != Protocol::Acp {
            return Err(anyhow!("resume is only supported over ACP"));
        }
        paths::ide::note_folder(cwd);
        let resume = self.request("session/resume", json!({ "sessionId": session_id, "cwd": cwd }));
        let reply = tokio::time::timeout(RESUME_TIMEOUT, resume).await.map_err(|_| anyhow!("the agent did not resume the session within 60 s"))??;
        self.remember_session_folder(session_id, cwd);
        Ok(acp_session_info(&reply))
    }

    /// Whether the agent declared resume support at initialize.
    pub fn supports_resume(&self) -> bool {
        self.supports_resume.load(Ordering::Relaxed)
    }
}
