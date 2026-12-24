use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use tokio::task::LocalSet;

use crate::keys::{ProviderChoice, load_choice};
use crate::provider::rate_limit::RateLimiter;
use crate::session::state::Session;
use crate::session::store::default_dir;
use crate::turn::{ChatBackend, StreamBackend};

pub type ChooseProvider = Rc<dyn Fn(Option<&str>, Option<&str>) -> Result<ProviderChoice, String>>;

pub struct ServerDeps<B> {
    pub new_backend: Rc<dyn Fn(&ProviderChoice) -> B>,
    pub choose_provider: ChooseProvider,
    pub store_dir: PathBuf,
    pub rules: Option<String>,
}

pub struct Server<B> {
    pub(super) deps: ServerDeps<B>,
    pub(super) sessions: RefCell<HashMap<String, Rc<Session>>>,
    pub(super) counter: Cell<u64>,
    output: mpsc::UnboundedSender<String>,
    /// Requests this agent sent to Mirai, by id, waiting for the reply message.
    replies: RefCell<HashMap<u64, oneshot::Sender<Value>>>,
    next_request_id: Cell<u64>,
}

type MethodResult = Result<Value, String>;

impl<B: ChatBackend + 'static> Server<B> {
    pub(super) fn send(&self, message: Value) {
        let _ = self.output.send(message.to_string());
    }

    pub(super) fn send_update(&self, session_id: &str, update: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": session_id, "update": update } }));
    }

    fn send_reply(&self, id: Value, result: MethodResult) {
        let reply = match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(message) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": message } }),
        };
        self.send(reply);
    }

    /// Sends a request to Mirai; the receiver gets its whole reply message, or fails when Mirai goes away.
    pub(super) fn request(&self, method: &str, params: Value) -> oneshot::Receiver<Value> {
        let id = self.next_request_id.get() + 1;
        self.next_request_id.set(id);
        let (sender, receiver) = oneshot::channel();
        self.replies.borrow_mut().insert(id, sender);
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        receiver
    }

    fn on_reply(&self, message: Value) {
        let Some(id) = message.get("id").and_then(Value::as_u64) else { return };
        if let Some(sender) = self.replies.borrow_mut().remove(&id) {
            let _ = sender.send(message);
        }
    }

    fn handle_message(self: &Rc<Self>, message: Value) {
        let Some(method) = message.get("method").and_then(Value::as_str).map(String::from) else {
            return self.on_reply(message);
        };
        let params = message.get("params").cloned().unwrap_or_default();
        let Some(id) = message.get("id").cloned() else {
            if method == "session/cancel" {
                self.cancel(&params);
            }
            return;
        };
        if method == "session/prompt" {
            let server = self.clone();
            tokio::task::spawn_local(async move {
                let result = server.prompt(&params).await;
                server.send_reply(id, result);
            });
            return;
        }
        let result = self.handle_request(&method, &params);
        self.send_reply(id, result);
    }

    fn handle_request(&self, method: &str, params: &Value) -> MethodResult {
        match method {
            "initialize" => Ok(Self::initialize()),
            "session/new" => self.new_session(params),
            "session/load" => self.load_session(params),
            "session/list" => Ok(self.list_sessions(params)),
            "session/set_model" => self.set_model(params),
            "session/set_mode" => self.set_mode(params),
            "session/set_config_option" => self.set_config_option(params),
            other => Err(format!("method not found: {other}")),
        }
    }

    fn cancel_all(&self) {
        self.sessions.borrow().values().for_each(|session| {
            session.cancel.send_replace(true);
        });
        self.replies.borrow_mut().clear();
    }
}

pub async fn serve<B, Input, Output>(input: Input, output: Output, deps: ServerDeps<B>)
where
    B: ChatBackend + 'static,
    Input: AsyncBufRead + Unpin,
    Output: AsyncWrite + Unpin + 'static,
{
    let (sender, receiver) = mpsc::unbounded_channel();
    let writer = tokio::task::spawn_local(write_lines(receiver, output));
    let server = Rc::new(Server {
        deps,
        sessions: RefCell::default(),
        counter: Cell::new(0),
        output: sender,
        replies: RefCell::default(),
        next_request_id: Cell::new(0),
    });
    let mut lines = input.lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Ok(message) = serde_json::from_str::<Value>(&line) {
            server.handle_message(message);
        }
    }
    server.cancel_all();
    drop(server);
    let _ = writer.await;
}

async fn write_lines<Output: AsyncWrite + Unpin>(mut receiver: mpsc::UnboundedReceiver<String>, mut output: Output) {
    while let Some(mut line) = receiver.recv().await {
        line.push('\n');
        if output.write_all(line.as_bytes()).await.is_err() || output.flush().await.is_err() {
            return;
        }
    }
}

pub async fn run_stdio() -> anyhow::Result<()> {
    let deps = ServerDeps {
        new_backend: Rc::new(backend_for),
        choose_provider: Rc::new(choose_from_environment),
        store_dir: default_dir(),
        rules: std::env::var("MIRAI_AGENT_RULES").ok(),
    };
    let local = LocalSet::new();
    local.run_until(serve(BufReader::new(tokio::io::stdin()), tokio::io::stdout(), deps)).await;
    Ok(())
}

fn backend_for(choice: &ProviderChoice) -> StreamBackend {
    let limiter = choice.request_limit.map(|limit| {
        RateLimiter::new(&rate_limit_dir(), &choice.provider_id, limit, &display_name(&choice.provider_id))
    });
    StreamBackend::with_limiter(limiter)
}

fn rate_limit_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".mirai").join("rate_limits")
}

fn display_name(provider_id: &str) -> String {
    let service = provider_id.split('-').next().unwrap_or(provider_id);
    if service == "nvidia" { "NVIDIA".to_string() } else { service.to_string() }
}

fn choose_from_environment(provider: Option<&str>, model: Option<&str>) -> Result<ProviderChoice, String> {
    let from_env = std::env::var("MIRAI_AGENT_PROVIDER").ok();
    let provider = provider.map(String::from).or(from_env).filter(|id| !id.is_empty()).ok_or("MIRAI_AGENT_PROVIDER is not set")?;
    let from_env_model = std::env::var("MIRAI_AGENT_MODEL").ok();
    let model = model.map(String::from).or(from_env_model);
    let mut choice = load_choice(&provider, model.as_deref())?;
    if let Some(label) = std::env::var("MIRAI_AGENT_LABEL").ok().filter(|label| !label.is_empty()) {
        choice.label = label;
    }
    Ok(choice)
}
