use std::path::PathBuf;
use std::rc::Rc;

use serde_json::{Value, json};

use super::rotator::{SingleKeyRotator, pick_another_key_message};
use super::server::Server;
use super::updates::{message_chunk, session_update, stop_reason, tool_call, tool_call_update};
use crate::keys::ProviderChoice;
use crate::mcp::{McpToolSet, servers_from_params};
use crate::prompt::system_prompt;
use crate::provider::ChatMessage;
use crate::session::state::{Session, new_session_id};
use crate::session::store::{SessionStore, list_sessions};
use crate::tools::{ToolContext, ToolRegistry};
use crate::turn::{ChatBackend, History, TurnSettings, TurnUpdate, run_turn};

type MethodResult = Result<Value, String>;

#[derive(Default)]
struct TurnEnd {
    stop_reason: Option<String>,
    error: Option<String>,
}

impl<B: ChatBackend + 'static> Server<B> {
    pub(super) fn initialize() -> Value {
        json!({
            "protocolVersion": 1,
            "agentCapabilities": { "loadSession": true, "mcpCapabilities": { "http": true, "sse": false } },
            "authMethods": []
        })
    }

    pub(super) fn new_session(&self, params: &Value) -> MethodResult {
        let cwd = cwd_of(params);
        let provider = self.choose(params)?;
        let id = new_session_id(self.next_counter());
        let system = format!("{}\nFolder: {}", system_prompt(self.deps.rules.as_deref()), cwd.display());
        let store = SessionStore::new(&self.deps.store_dir, &id);
        store.create(&cwd.display().to_string()).map_err(|error| format!("cannot save session: {error}"))?;
        let history = History::new(&system);
        store.append(history.messages()).map_err(|error| format!("cannot save session: {error}"))?;
        let reply = session_reply(&id, &provider);
        self.add_session(Session::new(id, cwd, history, provider, store).with_mcp_servers(servers_from_params(params)));
        Ok(reply)
    }

    pub(super) fn load_session(&self, params: &Value) -> MethodResult {
        let id = session_id_of(params)?;
        let store = SessionStore::new(&self.deps.store_dir, &id);
        let loaded = store.load().map_err(|error| format!("cannot load session {id}: {error}"))?;
        let provider = self.choose(params)?;
        let cwd = if loaded.cwd.is_empty() { cwd_of(params) } else { PathBuf::from(&loaded.cwd) };
        let history = History::from_messages(loaded.messages);
        self.replay(&id, &cwd, history.messages());
        let reply = session_reply(&id, &provider);
        self.add_session(Session::new(id, cwd, history, provider, store).with_mcp_servers(servers_from_params(params)));
        Ok(reply)
    }

    pub(super) fn list_sessions(&self, params: &Value) -> Value {
        let cwd = params.get("cwd").and_then(Value::as_str).unwrap_or_default();
        let sessions: Vec<Value> = list_sessions(&self.deps.store_dir, cwd)
            .into_iter()
            .map(|info| json!({ "sessionId": info.session_id, "title": info.title, "cwd": info.cwd, "updatedAt": info.updated_at }))
            .collect();
        json!({ "sessions": sessions })
    }

    pub(super) fn set_model(&self, params: &Value) -> MethodResult {
        let session = self.find_session(params)?;
        let model = params.get("modelId").and_then(Value::as_str).ok_or("missing modelId")?;
        session.provider.borrow_mut().set_model(model);
        Ok(json!({}))
    }

    /// Mode "read-only" refuses write, edit and shell (plan-first research); any other mode allows them again.
    pub(super) fn set_mode(&self, params: &Value) -> MethodResult {
        let session = self.find_session(params)?;
        let mode = params.get("modeId").and_then(Value::as_str).ok_or("missing modeId")?;
        session.read_only.set(mode == "read-only");
        Ok(json!({}))
    }

    pub(super) fn set_config_option(&self, params: &Value) -> MethodResult {
        let session = self.find_session(params)?;
        if params.get("configId").and_then(Value::as_str) == Some("model") {
            let model = params.get("value").and_then(Value::as_str).ok_or("missing value")?;
            session.provider.borrow_mut().set_model(model);
        }
        Ok(json!({}))
    }

    pub(super) fn cancel(&self, params: &Value) {
        if let Ok(session) = self.find_session(params) {
            session.cancel.send_replace(true);
        }
    }

    pub(super) async fn prompt(self: &Rc<Self>, params: &Value) -> MethodResult {
        let session = self.find_session(params)?;
        if session.running.replace(true) {
            return Err("a prompt is already running in this session".into());
        }
        let outcome = self.run_prompt(&session, &prompt_text(params)).await;
        session.running.set(false);
        outcome
    }

    async fn run_prompt(self: &Rc<Self>, session: &Session, text: &str) -> MethodResult {
        session.cancel.send_replace(false);
        let tools = self.session_tools(session).await;
        let choice = session.provider.borrow().clone();
        let mut history = session.history.borrow_mut();
        let pushed_before = history.pushed_count();
        history.push(ChatMessage::User { content: text.to_string() });
        let ctx = ToolContext {
            cwd: session.cwd.clone(),
            cancel: session.cancel.subscribe(),
            read_only: session.read_only.get(),
            reads: session.reads.clone(),
            approver: Some(self.approver(session)),
        };
        let settings = TurnSettings { context_window: choice.context_window, ..TurnSettings::default() };
        let mut rotator = SingleKeyRotator;
        let mut backend = (self.deps.new_backend)(&choice);
        let mut end = TurnEnd::default();
        run_turn(&mut backend, &mut rotator, &choice.configs[0], &mut history, &tools, &ctx, &settings, |update| {
            self.forward_update(session, choice.context_window, &update, &mut end);
        })
        .await;
        let new_messages = history.newest(history.pushed_count() - pushed_before);
        if let Err(error) = session.store.append(new_messages) {
            eprintln!("mirai-agent: cannot save session {}: {error}", session.id);
        }
        match end.error {
            Some(message) => Err(pick_another_key_message(&choice.label, &message)),
            None => Ok(json!({ "stopReason": stop_reason(end.stop_reason.as_deref().unwrap_or("end_turn")) })),
        }
    }

    /// Built-in tools plus the MCP tools of Mirai's shared pool. The servers are connected on the first
    /// prompt and kept; a cancelled connect, or one where every server failed, is tried again next prompt.
    async fn session_tools(&self, session: &Session) -> ToolRegistry {
        if session.mcp_servers.is_empty() {
            return ToolRegistry::new();
        }
        if let Some(set) = session.mcp_tools.borrow().clone() {
            return ToolRegistry::with_mcp(set);
        }
        let set = Rc::new(McpToolSet::connect(&session.mcp_servers, &session.cancel.subscribe()).await);
        for problem in &set.problems {
            eprintln!("mirai-agent: MCP server {problem}");
        }
        if !set.problems.is_empty() {
            let note = format!("MCP: could not use {}\n", set.problems.join("; "));
            self.send_update(&session.id, message_chunk("agent_thought_chunk", &note));
        }
        let cancelled = *session.cancel.borrow();
        if !cancelled && set.server_count() > 0 {
            *session.mcp_tools.borrow_mut() = Some(set.clone());
        }
        ToolRegistry::with_mcp(set)
    }

    fn forward_update(&self, session: &Session, context_window: u32, update: &TurnUpdate, end: &mut TurnEnd) {
        match update {
            TurnUpdate::Done { stop_reason } => end.stop_reason = Some(stop_reason.clone()),
            TurnUpdate::Error(message) => end.error = Some(message.clone()),
            _ => {}
        }
        if let Some(payload) = session_update(update, &session.cwd, context_window) {
            self.send_update(&session.id, payload);
        }
    }

    fn replay(&self, session_id: &str, cwd: &std::path::Path, messages: &[ChatMessage]) {
        for message in messages {
            match message {
                ChatMessage::User { content } => self.send_update(session_id, message_chunk("user_message_chunk", content)),
                ChatMessage::Assistant { content, tool_calls } => {
                    if let Some(text) = content.as_deref().filter(|text| !text.is_empty()) {
                        self.send_update(session_id, message_chunk("agent_message_chunk", text));
                    }
                    for call in tool_calls {
                        let args = serde_json::from_str(&call.arguments).unwrap_or_else(|_| json!({}));
                        self.send_update(session_id, tool_call(&call.id, &call.name, &args, cwd));
                    }
                }
                ChatMessage::Tool { tool_call_id, content } => {
                    self.send_update(session_id, tool_call_update(tool_call_id, content, false));
                }
                ChatMessage::System { .. } => {}
            }
        }
    }

    fn choose(&self, params: &Value) -> Result<ProviderChoice, String> {
        let provider = params.pointer("/_meta/provider").and_then(Value::as_str);
        let model = params.pointer("/_meta/model").and_then(Value::as_str);
        (self.deps.choose_provider)(provider, model)
    }

    fn next_counter(&self) -> u64 {
        self.counter.set(self.counter.get() + 1);
        self.counter.get()
    }

    fn add_session(&self, session: Session) {
        self.sessions.borrow_mut().insert(session.id.clone(), Rc::new(session));
    }

    fn find_session(&self, params: &Value) -> Result<Rc<Session>, String> {
        let id = session_id_of(params)?;
        self.sessions.borrow().get(&id).cloned().ok_or_else(|| format!("unknown session {id}"))
    }
}

fn session_id_of(params: &Value) -> Result<String, String> {
    params.get("sessionId").and_then(Value::as_str).map(String::from).ok_or_else(|| "missing sessionId".to_string())
}

fn cwd_of(params: &Value) -> PathBuf {
    PathBuf::from(params.get("cwd").and_then(Value::as_str).unwrap_or("."))
}

fn prompt_text(params: &Value) -> String {
    let blocks = params.get("prompt").and_then(Value::as_array).cloned().unwrap_or_default();
    let texts: Vec<&str> = blocks.iter().filter_map(|block| block.get("text").and_then(Value::as_str)).collect();
    texts.join("\n")
}

fn session_reply(session_id: &str, provider: &ProviderChoice) -> Value {
    let models: Vec<Value> = provider.models.iter().map(|model| json!({ "modelId": model, "name": model })).collect();
    json!({
        "sessionId": session_id,
        "models": { "availableModels": models, "currentModelId": provider.model }
    })
}
