//! Owns one extension host: starts it when asked (Mirai starts it only when an extension with code needs it), runs
//! its session on a thread of its own, restarts it when it crashes, and stops it cleanly.
//! Other threads talk to the host through `HostHandle`: commands in, replies out through reply functions.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::features::registry::SharedRegistry;
use crate::main_thread::{MainThread, SharedState, UiSink};
use crate::rpc::Reply;
use crate::pending::{CallId, PendingCalls, ReplyFn, error_result};
use crate::scan::ScannedExtension;
use crate::session::{CallResult, Session, SessionPaths};
use crate::{ExtensionHost, HostOptions, Inbox, Runtime, Waker};

/// What the host is doing, for a status entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Stopped,
    Starting,
    /// Up, with the time the handshake and `$startExtensionHost` took.
    Running { started_in: Duration },
    /// It exited by itself and will start again after a pause.
    Restarting { attempt: u32 },
    /// It crashed too often, or could not start; `error` says why. `start` tries again.
    Failed { error: String },
}

/// Everything a start needs; kept for restarts.
#[derive(Clone)]
pub struct Config {
    pub runtime: Runtime,
    pub executable: PathBuf,
    /// The folder that holds out-exthost/bootstrap-exthost.js.
    pub app_root: PathBuf,
    pub user_data: PathBuf,
    pub folders: Vec<PathBuf>,
    pub extensions: Vec<ScannedExtension>,
    /// Flat `section.key` user settings for the extensions.
    pub settings: Map<String, Value>,
    /// The version extensions see as `vscode.version`; use `crate::VSCODE_API_VERSION`, not Mirai's version.
    pub version: String,
    /// Events to activate once the host is up (`*`, `onStartupFinished`).
    pub startup_events: Vec<String>,
    /// Where host requests for the window go; `None` answers them all with `undefined`.
    pub ui_sink: Option<UiSink>,
}

/// Restart policy: at most `MAX_RESTARTS` crashes within `RESTART_WINDOW`, waiting longer after each.
const MAX_RESTARTS: u32 = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(300);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_GRACE: Duration = Duration::from_secs(5);
const LONGEST_PUMP_WAIT: Duration = Duration::from_secs(1);

/// Runs on the supervisor thread each time a host is up again (also the first time): resend open documents here.
pub type StartedHook = Arc<dyn Fn() + Send + Sync>;

pub(crate) struct CallRequest {
    pub id: CallId,
    pub proxy: &'static str,
    pub method: &'static str,
    pub args_json: Vec<u8>,
    pub timeout: Duration,
    pub reply: ReplyFn,
}

pub(crate) enum Command {
    Stop,
    ActivateByEvent(String),
    Notify { proxy: &'static str, method: &'static str, args_json: Vec<u8> },
    /// JSON arguments that may hold `{"$vsbuffer": base64}` buffers.
    NotifyValues { proxy: String, method: String, args: Vec<Value> },
    /// The UI's answer to a host request it took on.
    Reply { req: u32, result: Result<Reply, Value> },
    Call(CallRequest),
    Cancel(CallId),
    /// The window opened another project: the running host gets the new workspace folders (no restart).
    SetFolders(Vec<PathBuf>),
    /// A `mirai://<extension>/…` link from the browser (an extension's sign-in coming back).
    OpenUri(String),
}

/// A cloneable way to reach the host from any thread. Nothing here waits for the host.
#[derive(Clone)]
pub struct HostHandle {
    sender: Sender<Command>,
    waker: Arc<Mutex<Waker>>,
    next_call_id: Arc<AtomicU64>,
}

impl HostHandle {
    fn send(&self, command: Command) {
        if let Err(failed) = self.sender.send(command) {
            fail_command(failed.0, "the extension host is not running");
            return;
        }
        self.waker.lock().unwrap().wake();
    }

    /// Sends `proxy.method` with `args_json` (`[a,b,c]`) and ignores the reply.
    pub fn notify(&self, proxy: &'static str, method: &'static str, args_json: Vec<u8>) {
        self.send(Command::Notify { proxy, method, args_json });
    }

    pub fn notify_values(&self, proxy: &'static str, method: &'static str, args: &[Value]) {
        self.notify(proxy, method, serde_json::to_vec(args).expect("JSON values always encode"));
    }

    /// Like `notify_values`; buffers written as `{"$vsbuffer": base64}` cross as real VSBuffers.
    pub fn notify_with_buffers(&self, proxy: &str, method: &str, args: Vec<Value>) {
        self.send(Command::NotifyValues { proxy: proxy.to_owned(), method: method.to_owned(), args });
    }

    /// Answers host request `req` that a `UiRequest` carried. Call it exactly once per request.
    pub fn reply(&self, req: u32, result: Result<Reply, Value>) {
        self.send(Command::Reply { req, result });
    }

    /// Activates the extensions listening to `event` (`onLanguage:php`).
    pub fn activate_by_event(&self, event: &str) {
        self.send(Command::ActivateByEvent(event.to_owned()));
    }

    /// Another project opened: extensions keep running and see the new folders (`onDidChangeWorkspaceFolders`).
    /// A crash restart after this starts in these folders too.
    pub fn set_folders(&self, folders: Vec<PathBuf>) {
        self.send(Command::SetFolders(folders));
    }

    /// Hands a `mirai://<publisher.name>/…` link to that extension's `registerUriHandler`.
    pub fn open_uri(&self, uri: &str) {
        self.send(Command::OpenUri(uri.to_owned()));
    }

    pub fn allocate_call_id(&self) -> CallId {
        self.next_call_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Sends a cancellable request; `reply` runs on the supervisor thread with the result, an error after `timeout`,
    /// or an error when the call is cancelled or the host goes away.
    pub fn send_call(&self, id: CallId, proxy: &'static str, method: &'static str, args_json: Vec<u8>, timeout: Duration, reply: ReplyFn) {
        self.send(Command::Call(CallRequest { id, proxy, method, args_json, timeout, reply }));
    }

    /// Like `send_call`; the result arrives on the returned receiver.
    pub fn call(&self, proxy: &'static str, method: &'static str, args_json: Vec<u8>, timeout: Duration) -> (CallId, Receiver<CallResult>) {
        let (sender, receiver) = channel();
        let id = self.allocate_call_id();
        self.send_call(id, proxy, method, args_json, timeout, Box::new(move |result| drop(sender.send(result))));
        (id, receiver)
    }

    /// Tells the host to cancel the call; its reply function gets an error.
    pub fn cancel(&self, id: CallId) {
        self.send(Command::Cancel(id));
    }

    /// A handle that talks to a receiver instead of a host, for tests.
    #[cfg(test)]
    pub(crate) fn detached() -> (HostHandle, Receiver<Command>) {
        let (sender, receiver) = channel();
        let waker = Arc::new(Mutex::new(Inbox::default().waker()));
        (HostHandle { sender, waker, next_call_id: Arc::default() }, receiver)
    }
}

fn fail_command(command: Command, message: &str) {
    if let Command::Call(request) = command {
        (request.reply)(error_result(message));
    }
}

pub struct Supervisor {
    state: Arc<Mutex<State>>,
    commands: Option<(Sender<Command>, Arc<Mutex<Waker>>)>,
    thread: Option<JoinHandle<()>>,
    next_call_id: Arc<AtomicU64>,
    registry: SharedRegistry,
    shared: SharedState,
    on_started: Option<StartedHook>,
}

impl Default for Supervisor {
    fn default() -> Self {
        Supervisor {
            state: Arc::new(Mutex::new(State::Stopped)),
            commands: None,
            thread: None,
            next_call_id: Arc::new(AtomicU64::new(1)),
            registry: SharedRegistry::default(),
            shared: SharedState::default(),
            on_started: None,
        }
    }
}

impl Supervisor {
    /// The state cell, to read later from another thread.
    pub fn state_cell(&self) -> Arc<Mutex<State>> {
        self.state.clone()
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.state(), State::Running { .. })
    }

    /// The formatters the host's extensions registered (emptied when the host restarts).
    pub fn registry(&self) -> SharedRegistry {
        self.registry.clone()
    }

    /// Commands, context keys and content providers extensions registered (emptied when the host restarts).
    pub fn shared(&self) -> SharedState {
        self.shared.clone()
    }

    /// A handle for the current start; ask again after `stop` and `start`.
    pub fn handle(&self) -> Option<HostHandle> {
        let (sender, waker) = self.commands.as_ref()?;
        Some(HostHandle { sender: sender.clone(), waker: waker.clone(), next_call_id: self.next_call_id.clone() })
    }

    /// Set before `start`; see `StartedHook`.
    pub fn on_host_started(&mut self, hook: StartedHook) {
        self.on_started = Some(hook);
    }

    /// Starts the host on its own thread unless it already runs.
    pub fn start(&mut self, config: Config) {
        if self.thread.as_ref().is_some_and(|thread| !thread.is_finished()) {
            return;
        }
        let (sender, receiver) = channel();
        let inbox = Inbox::default();
        let waker = Arc::new(Mutex::new(inbox.waker()));
        let context = RunContext { state: self.state.clone(), waker: waker.clone(), registry: self.registry.clone(), shared: self.shared.clone(), on_started: self.on_started.clone() };
        *context.state.lock().unwrap() = State::Starting;
        let thread = std::thread::Builder::new()
            .name("exthost-supervisor".into())
            .spawn(move || run(config, inbox, receiver, context))
            .expect("spawn exthost supervisor thread");
        self.commands = Some((sender, waker));
        self.thread = Some(thread);
    }

    /// Activates the extensions listening to `event` (`onLanguage:php`); dropped when the host is not up.
    pub fn activate_by_event(&self, event: &str) {
        if let Some(handle) = self.handle() {
            handle.activate_by_event(event);
        }
    }

    /// Sends Terminate, waits up to 5 s for the host to exit, then kills it.
    pub fn stop(&mut self) {
        if let Some((sender, waker)) = self.commands.take() {
            let _ = sender.send(Command::Stop);
            waker.lock().unwrap().wake();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        *self.state.lock().unwrap() = State::Stopped;
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn set(state: &Mutex<State>, value: State) {
    *state.lock().unwrap() = value;
}

struct RunContext {
    state: Arc<Mutex<State>>,
    waker: Arc<Mutex<Waker>>,
    registry: SharedRegistry,
    shared: SharedState,
    on_started: Option<StartedHook>,
}

/// The supervisor thread: start, serve until the host exits or Stop comes, restart within the policy.
fn run(mut config: Config, mut inbox: Inbox, commands: Receiver<Command>, context: RunContext) {
    let state = &context.state;
    let mut crashes: Vec<Instant> = Vec::new();
    loop {
        let started = Instant::now();
        context.registry.lock().unwrap().clear();
        context.shared.lock().unwrap().clear();
        let mut session = match start_session(&config, inbox, &context.registry, &context.shared) {
            Ok(session) => session,
            Err(error) => {
                set(state, State::Failed { error: format!("{error:#}") });
                return;
            }
        };
        set(state, State::Running { started_in: started.elapsed() });
        if let Some(hook) = &context.on_started {
            hook();
        }
        for event in &config.startup_events {
            session.start_activation(event);
        }

        let mut pending = PendingCalls::default();
        let stopped = serve(&mut session, &commands, &mut pending, &mut config.folders);
        pending.fail_all("the extension host stopped");
        if stopped {
            session.host.shut_down(STOP_GRACE);
            return;
        }

        // The host went away by itself: a crash.
        let code = session.host.exited().flatten();
        drop(session);
        let now = Instant::now();
        crashes.retain(|time| now.duration_since(*time) < RESTART_WINDOW);
        crashes.push(now);
        let attempt = crashes.len() as u32;
        if attempt > MAX_RESTARTS {
            set(state, State::Failed { error: format!("the extension host stopped {attempt} times in 5 minutes (last exit code {code:?})") });
            drain_commands(&commands, &mut config.folders);
            return;
        }
        set(state, State::Restarting { attempt });
        // 1 s, 2 s, 4 s; a Stop during the pause ends the thread.
        match commands.recv_timeout(Duration::from_secs(1 << (attempt - 1))) {
            Ok(Command::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            Ok(Command::SetFolders(folders)) => config.folders = folders,
            Ok(other) => fail_command(other, "the extension host is restarting"),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        // Commands queued while it was down describe documents the new host does not have.
        if drain_commands(&commands, &mut config.folders) {
            return;
        }
        set(state, State::Starting);
        // A new host needs a new inbox; point the supervisor's waker at it so commands arrive at once.
        inbox = Inbox::default();
        *context.waker.lock().unwrap() = inbox.waker();
    }
}

/// Drops every queued command (a folder change is kept for the next start); true when one of them was Stop.
fn drain_commands(commands: &Receiver<Command>, folders: &mut Vec<PathBuf>) -> bool {
    loop {
        match commands.try_recv() {
            Ok(Command::Stop) => return true,
            Ok(Command::SetFolders(new_folders)) => *folders = new_folders,
            Ok(other) => fail_command(other, "the extension host is not running"),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => return true,
        }
    }
}

/// Serves commands and host messages until the host exits (false) or Mirai asks to stop (true).
fn serve(session: &mut Session, commands: &Receiver<Command>, pending: &mut PendingCalls, folders: &mut Vec<PathBuf>) -> bool {
    loop {
        loop {
            match commands.try_recv() {
                Ok(Command::Stop) | Err(TryRecvError::Disconnected) => return true,
                Ok(command) => run_command(session, pending, command, folders),
                Err(TryRecvError::Empty) => break,
            }
        }
        let wait = pending.next_deadline().map_or(LONGEST_PUMP_WAIT, |deadline| deadline.saturating_duration_since(Instant::now()).min(LONGEST_PUMP_WAIT));
        match session.pump(wait) {
            Ok(true) => {
                if session.host.exited().is_some() {
                    return false;
                }
            }
            Ok(false) => return false,
            Err(error) => eprintln!("[exthost] {error:#}"),
        }
        pending.poll(|request| session.take_result(request));
        for request in pending.expire(Instant::now()) {
            session.cancel_request(request);
        }
        session.warn_slow_activations();
    }
}

fn run_command(session: &mut Session, pending: &mut PendingCalls, command: Command, folders: &mut Vec<PathBuf>) {
    match command {
        Command::Stop => {}
        Command::SetFolders(new_folders) => {
            if *folders != new_folders {
                // Workspace storage stays on the project this host started in: activated extensions hold its
                // workspaceState in memory, and writing it into another project's file would mix the two.
                session.notify("ExtHostWorkspace", "$acceptWorkspaceData", vec![crate::session::workspace_data(&new_folders)]);
                *folders = new_folders;
            }
        }
        Command::ActivateByEvent(event) => session.start_activation(&event),
        Command::OpenUri(uri) => session.open_app_uri(&uri),
        Command::Notify { proxy, method, args_json } => session.notify_raw(proxy, method, &args_json),
        Command::NotifyValues { proxy, method, args } => session.notify(&proxy, &method, args),
        Command::Reply { req, result } => session.reply_later(req, result),
        Command::Call(request) => {
            let req = session.send_raw(request.proxy, request.method, &request.args_json, true);
            pending.insert(req, request.id, Instant::now() + request.timeout, request.reply);
        }
        Command::Cancel(id) => {
            if let Some(request) = pending.cancel(id) {
                session.cancel_request(request);
            }
        }
    }
}

fn start_session(config: &Config, inbox: Inbox, registry: &SharedRegistry, shared: &SharedState) -> anyhow::Result<Session> {
    let paths = SessionPaths { app_root: &config.app_root, user_data: &config.user_data, folders: &config.folders };
    let init = crate::session::init_data(&paths, &config.extensions, &config.version);
    let entry = config.app_root.join("out-exthost").join("bootstrap-exthost.js");
    anyhow::ensure!(entry.is_file(), "the extension host bundle is missing: {}", entry.display());
    if let Err(error) = crate::node_pty_shim::ensure(&config.app_root) {
        eprintln!("[exthost] could not write the node-pty stand-in: {error}");
    }
    let options = HostOptions {
        runtime: config.runtime,
        executable: &config.executable,
        entry: &entry,
        extra_env: Vec::new(),
        extra_args: Vec::new(),
        inbox,
        timeout: HANDSHAKE_TIMEOUT,
    };
    let host = ExtensionHost::start(options, &init)?;
    let mut session = Session::new(host);
    session.registry = registry.clone();
    let workspace_id = (!config.folders.is_empty()).then(|| crate::session::workspace_id(&config.folders));
    session.main = MainThread::new(&config.user_data, workspace_id.as_deref(), &config.settings, shared.clone(), config.ui_sink.clone());
    shared.lock().unwrap().set_config(crate::config::context_keys(&config.extensions, session.main.settings.values()));
    let configuration = crate::config::init_data(&config.extensions, session.main.settings.values());
    session.start(&config.extensions, configuration, crate::session::workspace_data(&config.folders), HANDSHAKE_TIMEOUT)?;
    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_without_a_host_fails_calls_at_once() {
        let (handle, receiver) = HostHandle::detached();
        drop(receiver);
        let (_, reply) = handle.call("ExtHostLanguageFeatures", "$x", b"[]".to_vec(), Duration::from_secs(1));
        assert!(matches!(reply.try_recv(), Ok(CallResult::Err(_))));
    }

    #[test]
    fn a_project_switch_while_the_host_is_down_is_kept_for_the_next_start() {
        let (handle, receiver) = HostHandle::detached();
        handle.set_folders(vec![PathBuf::from("second")]);
        let mut folders = vec![PathBuf::from("first")];
        assert!(!drain_commands(&receiver, &mut folders));
        assert_eq!(folders, vec![PathBuf::from("second")]);
        drop(handle);
    }

    #[test]
    fn calls_get_increasing_ids_and_queue_in_order() {
        let (handle, receiver) = HostHandle::detached();
        let (first, _) = handle.call("ExtHostLanguageFeatures", "$a", b"[]".to_vec(), Duration::from_secs(1));
        let (second, _) = handle.call("ExtHostLanguageFeatures", "$b", b"[]".to_vec(), Duration::from_secs(1));
        handle.cancel(first);
        assert!(second > first);
        assert!(matches!(receiver.try_recv(), Ok(Command::Call(request)) if request.id == first));
        assert!(matches!(receiver.try_recv(), Ok(Command::Call(request)) if request.id == second));
        assert!(matches!(receiver.try_recv(), Ok(Command::Cancel(id)) if id == first));
    }
}
