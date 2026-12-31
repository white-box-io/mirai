//! Main-thread side of one extension host session: init data, the startup calls the workbench's MainThread* actors
//! make, and a dispatcher for requests from the host. Cut down from rscode's session.rs: no settings files, storage,
//! secrets, file system or search yet; every MainThread* request it does not know answers `undefined`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::features::registry::SharedRegistry;
use crate::main_thread::{Handled, MainThread};
use crate::pending::PendingActivations;
use crate::rpc::{self, Arg, Message, Reply};
use crate::scan::ScannedExtension;
use crate::{ExtensionHost, Incoming, proxy_id, proxy_name};

mod asks;
mod auth;
mod host_requests;
mod startup_data;
mod urls;

pub use host_requests::{app_uri, log_level_name};
pub use urls::parse_app_uri;
pub use startup_data::{SessionPaths, URL_PROTOCOL, init_data, window_logs_path, workspace_data, workspace_id, workspace_identity};

/// workspace.ts `WorkbenchMode.Editor`.
pub const WORKBENCH_MODE_EDITOR: u8 = 1;

#[derive(Debug)]
pub enum CallResult {
    Ok(Reply),
    Err(Option<Value>),
}

/// What the main thread saw from the host during a session.
#[derive(Default, Debug)]
pub struct SessionLog {
    /// "Proxy.$method" -> number of requests from the host.
    pub host_calls: BTreeMap<String, u32>,
    /// Extension id -> activation error message.
    pub activation_errors: BTreeMap<String, String>,
    pub activated: Vec<String>,
    /// Lowercase ids of extensions whose activation started (`$onWillActivateExtension`).
    pub activation_started: HashSet<String>,
    /// The last console lines of the host, newest last, at most `CONSOLE_LINES`.
    pub console: Vec<String>,
}

const CONSOLE_LINES: usize = 200;
const ACTIVATED_EXTENSIONS: usize = 200;
const MAX_ORPHAN_REPLIES: usize = 1024;

impl SessionLog {
    fn push_console(&mut self, line: String) {
        if self.console.len() == CONSOLE_LINES {
            self.console.remove(0);
        }
        self.console.push(line);
    }

    fn push_activated(&mut self, id: String) {
        if self.activated.len() == ACTIVATED_EXTENSIONS {
            self.activated.remove(0);
        }
        self.activated.push(id);
    }
}

pub struct Session {
    pub host: ExtensionHost,
    pub(crate) next_req: u32,
    pub(crate) results: HashMap<u32, CallResult>,
    /// Requests whose reply nobody takes: dropped when it arrives.
    pub(crate) unawaited: HashSet<u32>,
    /// The formatters extensions register; shared with the supervisor's owner.
    pub registry: SharedRegistry,
    pub log: SessionLog,
    /// `IExtensionDescription`s by lowercase id, for `$getExtension`.
    extensions: HashMap<String, Arc<Value>>,
    /// `isWorkspaceTrusted` for `$initializeWorkspace`.
    pub workspace_trusted: bool,
    /// Prints every message both ways to stderr (MIRAI_EXTHOST_TRACE).
    pub(crate) trace: bool,
    /// Storage, secrets, settings, commands and the UI sink.
    pub main: MainThread,
    /// The extensions of this session, for settings changes.
    pub(crate) scanned: Vec<ScannedExtension>,
    /// Our request to the host -> the host request waiting on its answer (`executeCommand` of an extension command).
    pub(crate) relays: HashMap<u32, u32>,
    /// Activations sent without waiting, until the host answers them.
    activations: PendingActivations,
    /// "Proxy.$method" calls already logged as not supported.
    unsupported: HashSet<String>,
    /// Sign-in providers and the sessions extensions asked for (`auth.rs`).
    auth: auth::Auth,
    /// Extensions' `mirai://` link handlers (`urls.rs`).
    urls: urls::Urls,
    /// Questions to the user waiting for an answer (`asks.rs`).
    asks: asks::Asks,
}

impl Session {
    pub fn new(host: ExtensionHost) -> Self {
        Session {
            host,
            next_req: 0,
            results: HashMap::new(),
            unawaited: HashSet::new(),
            registry: SharedRegistry::default(),
            log: SessionLog::default(),
            extensions: HashMap::new(),
            workspace_trusted: true,
            trace: std::env::var_os("MIRAI_EXTHOST_TRACE").is_some(),
            main: MainThread::detached(),
            scanned: Vec::new(),
            relays: HashMap::new(),
            activations: PendingActivations::default(),
            unsupported: HashSet::new(),
            auth: auth::Auth::default(),
            urls: urls::Urls::default(),
            asks: asks::Asks::default(),
        }
    }

    /// Sends `proxy.method` with JSON arguments (VSBuffers as `{"$vsbuffer": base64}`); answers the request number.
    pub fn send_values(&mut self, proxy: &str, method: &str, args: Vec<Value>) -> u32 {
        self.send(proxy, method, args.into_iter().map(Arg::from_value).collect(), false)
    }

    /// Answers a host request the UI (or a relay) took on: `Ok` with the value, `Err` with a serialized error.
    pub fn reply_later(&mut self, req: u32, result: Result<Reply, Value>) {
        // The user's answer to a question of ours (a sign-in or a link), not a host request.
        if self.take_ask_answer(req, &result) {
            return;
        }
        let message = match result {
            Ok(value) => Message::ReplyOk { req, value },
            Err(error) => Message::ReplyErr { req, error: Some(error) },
        };
        self.host.send(rpc::encode(&message));
    }

    /// The calls the workbench makes once the handshake is done (MainThreadConfiguration, MainThreadWorkspace,
    /// MainThreadTelemetry constructors, then the extension service).
    pub fn start(&mut self, extensions: &[ScannedExtension], configuration: Value, workspace: Value, timeout: Duration) -> anyhow::Result<()> {
        self.extensions = extensions.iter().map(|e| (e.id.to_lowercase(), e.description.clone())).collect();
        self.scanned = extensions.to_vec();
        self.notify("ExtHostConfiguration", "$initializeConfiguration", vec![configuration]);
        self.notify("ExtHostWorkspace", "$initializeWorkspace", vec![workspace, json!(WORKBENCH_MODE_EDITOR), json!(self.workspace_trusted)]);
        // TelemetryLevel.NONE and supportsTelemetry = false: Mirai sends no telemetry.
        self.notify("ExtHostTelemetry", "$initializeTelemetryLevel", vec![json!(0), json!(false), json!({ "usage": false, "error": false })]);
        // MainThreadEditorTabs sends the model on construction; an empty window has one active group with no tabs.
        self.notify("ExtHostEditorTabs", "$acceptEditorTabModel", vec![json!([{ "isActive": true, "viewColumn": 0, "groupId": 0, "tabs": [] }])]);
        let delta = json!({ "versionId": 1, "toRemove": [], "toAdd": [], "addActivationEvents": {}, "myToRemove": [], "myToAdd": [] });
        match self.request("ExtHostExtensionService", "$startExtensionHost", vec![Arg::Json(delta)], Some(timeout))? {
            CallResult::Ok(_) => Ok(()),
            CallResult::Err(error) => anyhow::bail!("ExtHostExtensionService.$startExtensionHost failed: {}", error.unwrap_or(Value::Null)),
        }
    }

    /// `ExtHostExtensionService.$activateByEvent(event, ActivationKind.Normal)`; activates every extension
    /// listening to `event` (`onLanguage:php`, `*`, `onStartupFinished`).
    pub fn activate_by_event(&mut self, event: &str, timeout: Duration) -> anyhow::Result<()> {
        match self.request("ExtHostExtensionService", "$activateByEvent", vec![Arg::Json(json!(event)), Arg::Json(json!(0))], Some(timeout))? {
            CallResult::Ok(_) => Ok(()),
            CallResult::Err(error) => anyhow::bail!("activating {event} failed: {}", error.unwrap_or(Value::Null)),
        }
    }

    /// Like `activate_by_event` without waiting: `pump` takes the reply and logs a failure. An event still
    /// unanswered is not sent again.
    pub fn start_activation(&mut self, event: &str) {
        if self.activations.is_waiting(event) {
            return;
        }
        let args = vec![Arg::Json(json!(event)), Arg::Json(json!(0))];
        let req = self.send("ExtHostExtensionService", "$activateByEvent", args, false);
        self.activations.insert(req, event.to_owned(), Instant::now());
    }

    /// Logs each activation that has been unanswered for long, once; it is not cancelled.
    pub fn warn_slow_activations(&mut self) {
        for event in self.activations.newly_slow(Instant::now()) {
            eprintln!("[exthost] activating {event} has not finished yet");
        }
    }

    /// Sends a request and drops its reply.
    pub fn notify(&mut self, proxy: &str, method: &str, args: Vec<Value>) {
        let req = self.send(proxy, method, args.into_iter().map(Arg::from_value).collect(), false);
        if self.results.remove(&req).is_none() {
            self.mark_unawaited(req);
        }
    }

    fn send(&mut self, proxy: &str, method: &str, args: Vec<Arg>, cancellable: bool) -> u32 {
        if self.trace {
            eprintln!("main> {proxy}.{method} {args:?}");
        }
        self.next_req += 1;
        let req = self.next_req;
        let message = Message::Request { req, rpc_id: proxy_id(proxy), method: method.into(), args, cancellable };
        self.host.send(rpc::encode(&message));
        req
    }

    /// Sends a request and serves host requests until its reply arrives; `None` waits as long as the host is alive.
    pub fn request(&mut self, proxy: &str, method: &str, args: Vec<Arg>, timeout: Option<Duration>) -> anyhow::Result<CallResult> {
        let req = self.send(proxy, method, args, false);
        let deadline = timeout.map(|timeout| Instant::now() + timeout);
        loop {
            if let Some(result) = self.results.remove(&req) {
                return Ok(result);
            }
            let left = match deadline {
                Some(deadline) => match deadline.checked_duration_since(Instant::now()) {
                    Some(left) => left,
                    None => {
                        self.mark_unawaited(req);
                        return Err(anyhow::anyhow!("{proxy}.{method} timed out"));
                    }
                },
                None => Duration::from_secs(60),
            };
            match self.pump(left) {
                Ok(true) => {}
                Ok(false) => {
                    self.mark_unawaited(req);
                    anyhow::bail!("extension host exited during {proxy}.{method}");
                }
                Err(error) => {
                    self.mark_unawaited(req);
                    return Err(error);
                }
            }
        }
    }

    fn mark_unawaited(&mut self, req: u32) {
        self.unawaited.insert(req);
        while self.unawaited.len() > MAX_ORPHAN_REPLIES {
            let Some(oldest) = self.unawaited.iter().min().copied() else { break };
            self.unawaited.remove(&oldest);
        }
    }

    fn keep_reply(&mut self, req: u32, result: CallResult) {
        while self.results.len() >= MAX_ORPHAN_REPLIES {
            let Some(oldest) = self.results.keys().min().copied() else { break };
            self.results.remove(&oldest);
        }
        self.results.insert(req, result);
    }

    /// Handles one incoming message, waiting up to `timeout`. Returns false once the host is gone.
    pub fn pump(&mut self, timeout: Duration) -> anyhow::Result<bool> {
        self.expire_session_asks();
        let Some(incoming) = self.host.recv_timeout(timeout) else { return Ok(true) };
        let bytes = match incoming {
            Incoming::Message(bytes) => bytes,
            Incoming::Closed => return Ok(false),
            Incoming::Wake => return Ok(true),
        };
        match rpc::decode(&bytes)? {
            Message::Request { req, rpc_id, method, args, .. } => {
                self.host.send(rpc::encode(&Message::Acknowledged { req }));
                let proxy = proxy_name(rpc_id);
                if self.trace {
                    eprintln!("host> {proxy}.{method} {args:?}");
                }
                *self.log.host_calls.entry(format!("{proxy}.{method}")).or_default() += 1;
                let handled = match self.handle_sign_in(req, proxy, &method, &args) {
                    Some(handled) => handled,
                    None => match self.handle_main_thread(req, proxy, &method, &args) {
                        Some(handled) => handled,
                        None => Handled::Reply(self.handle_host_request(proxy, &method, &args)),
                    },
                };
                match handled {
                    Handled::Reply(value) => self.host.send(rpc::encode(&Message::ReplyOk { req, value })),
                    Handled::Error(error) => self.host.send(rpc::encode(&Message::ReplyErr { req, error: Some(error) })),
                    Handled::Later => {}
                }
            }
            Message::ReplyOk { req, value } => {
                if self.activations.finish(req).is_some() {
                } else if self.auth_waits_on(req) {
                    self.take_auth_reply(req, Ok(value));
                } else if let Some(waiting) = self.relays.remove(&req) {
                    self.reply_later(waiting, Ok(value));
                } else if !self.unawaited.remove(&req) {
                    self.keep_reply(req, CallResult::Ok(value));
                }
            }
            Message::ReplyErr { req, error } => {
                if let Some(event) = self.activations.finish(req) {
                    eprintln!("[exthost] activating {event} failed: {}", error.unwrap_or(Value::Null));
                } else if self.auth_waits_on(req) {
                    self.take_auth_reply(req, Err(error));
                } else if let Some(waiting) = self.relays.remove(&req) {
                    self.host.send(rpc::encode(&Message::ReplyErr { req: waiting, error }));
                } else if !self.unawaited.remove(&req) {
                    self.keep_reply(req, CallResult::Err(error));
                }
            }
            Message::Cancel { .. } | Message::Acknowledged { .. } => {}
        }
        Ok(true)
    }

    /// Serves host messages until `duration` has passed or the host is gone; false when it is gone.
    pub fn pump_for(&mut self, duration: Duration) -> anyhow::Result<bool> {
        let deadline = Instant::now() + duration;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            if !self.pump(left)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
