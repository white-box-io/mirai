//! One running language server: process, reader thread, requests, document sync, diagnostics.

use crate::framing::{encode_message, read_message};
use crate::job;
use crate::lock::LockSafe as _;
use crate::servers::hide_console_window;
use crate::uri::{normalize_path, path_to_uri, uri_to_path};
use lsp_types::{
    CodeAction, CodeActionOrCommand, CompletionResponse, Diagnostic, GotoDefinitionResponse, Hover, Location, LocationLink, Position, PublishDiagnosticsParams, Range, WorkspaceEdit,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);
const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_QUEUED_MESSAGES: usize = 2000;

type Reply = Result<Value, String>;

/// Messages wait here until the server has answered `initialize`.
#[derive(Default)]
struct Gate {
    ready: bool,
    queued: Vec<Value>,
}

struct Document {
    version: i32,
    text: String,
}

#[derive(Default)]
struct Published {
    revision: u64,
    items: Vec<Diagnostic>,
}

pub struct LspClient {
    name: String,
    root: PathBuf,
    pid: u32,
    process: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    next_id: AtomicI64,
    pending: Mutex<HashMap<i64, Sender<Reply>>>,
    gate: Mutex<Gate>,
    documents: Mutex<HashMap<PathBuf, Document>>,
    diagnostics: Mutex<HashMap<PathBuf, Published>>,
    alive: AtomicBool,
    resolves_completions: AtomicBool,
    inlay_hints: AtomicBool,
    /// The server's semantic token legend, once `initialize` answered with one.
    semantic_legend: Mutex<Option<lsp_types::SemanticTokensLegend>>,
    /// True when the server answers `semanticTokens/full` (else only `range`).
    semantic_full: AtomicBool,
    code_lens: AtomicBool,
    workspace_symbols: AtomicBool,
    last_activity: Mutex<Instant>,
}

impl LspClient {
    /// Starts the server and returns at once; `initialize` runs on a background thread.
    pub fn start(name: &str, program: &Path, args: &[&str], root: &Path) -> Result<Arc<Self>, String> {
        let mut command = Command::new(program);
        command.args(args).current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(open_log_file(name));
        hide_console_window(&mut command);
        let mut process = command.spawn().map_err(|error| format!("could not start {name}: {error}"))?;
        job::adopt(process.id());
        let stdin = process.stdin.take().ok_or("no stdin")?;
        let stdout = process.stdout.take().ok_or("no stdout")?;
        let client = Arc::new(Self {
            name: name.to_string(),
            root: normalize_path(root),
            pid: process.id(),
            process: Mutex::new(process),
            stdin: Mutex::new(stdin),
            next_id: AtomicI64::new(1),
            pending: Mutex::new(HashMap::new()),
            gate: Mutex::new(Gate::default()),
            documents: Mutex::new(HashMap::new()),
            diagnostics: Mutex::new(HashMap::new()),
            alive: AtomicBool::new(true),
            resolves_completions: AtomicBool::new(false),
            inlay_hints: AtomicBool::new(false),
            semantic_legend: Mutex::new(None),
            semantic_full: AtomicBool::new(false),
            code_lens: AtomicBool::new(false),
            workspace_symbols: AtomicBool::new(false),
            last_activity: Mutex::new(Instant::now()),
        });
        spawn_reader(Arc::downgrade(&client), stdout);
        let starting = client.clone();
        std::thread::spawn(move || starting.initialize());
        Ok(client)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// True when the server advertised `completionProvider.resolveProvider`.
    pub fn resolves_completions(&self) -> bool {
        self.resolves_completions.load(Ordering::SeqCst)
    }

    /// True when the server advertised `inlayHintProvider`.
    pub fn has_inlay_hints(&self) -> bool {
        self.inlay_hints.load(Ordering::SeqCst)
    }

    /// True when the server advertised `codeLensProvider`.
    pub fn has_code_lens(&self) -> bool {
        self.code_lens.load(Ordering::SeqCst)
    }

    /// The server's semantic token legend; None until `initialize` answered, or when it has none.
    pub fn semantic_legend(&self) -> Option<lsp_types::SemanticTokensLegend> {
        self.semantic_legend.lock_safe().clone()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn process_id(&self) -> u32 {
        self.pid
    }

    /// The text the server has for an open file (what its positions refer to).
    pub fn document_text(&self, path: &Path) -> Option<String> {
        self.documents.lock_safe().get(&normalize_path(path)).map(|document| document.text.clone())
    }

    pub fn open_document_count(&self) -> usize {
        self.documents.lock_safe().len()
    }

    pub fn last_activity(&self) -> Instant {
        *self.last_activity.lock_safe()
    }

    fn touch(&self) {
        *self.last_activity.lock_safe() = Instant::now();
    }

    /// LSP `shutdown` then `exit` on a background thread; the process is killed after three seconds.
    pub fn stop(self: &Arc<Self>) {
        let client = self.clone();
        std::thread::spawn(move || client.shut_down(SHUTDOWN_TIMEOUT));
    }

    /// Same as `stop`, but returns only when the server is gone (or `timeout` ran out twice over).
    pub fn stop_and_wait(self: &Arc<Self>, timeout: Duration) {
        let client = self.clone();
        let worker = std::thread::spawn(move || client.shut_down(timeout));
        let _ = worker.join();
    }

    fn shut_down(&self, timeout: Duration) {
        if self.is_alive() {
            let _ = self.request_now("shutdown", Value::Null, timeout);
            self.write(&notification("exit", Value::Null));
        }
        self.alive.store(false, Ordering::SeqCst);
        let deadline = Instant::now() + timeout;
        let mut process = self.process.lock_safe();
        while Instant::now() < deadline {
            if matches!(process.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = process.kill();
    }

    fn initialize(&self) {
        let reply = self.request_now("initialize", initialize_params(&self.name, &self.root), INITIALIZE_TIMEOUT);
        let answer = match reply {
            Ok(answer) => answer,
            Err(error) => {
                eprintln!("lsp {}: initialize failed: {error}", self.name);
                self.gate.lock_safe().queued.clear();
                self.fail_all_requests();
                return;
            }
        };
        self.resolves_completions.store(answer.pointer("/capabilities/completionProvider/resolveProvider").and_then(Value::as_bool).unwrap_or(false), Ordering::SeqCst);
        self.inlay_hints.store(inlay_hint_provider_present(&answer), Ordering::SeqCst);
        self.code_lens.store(answer.pointer("/capabilities/codeLensProvider").is_some_and(|provider| !provider.is_null() && provider != &Value::Bool(false)), Ordering::SeqCst);
        self.workspace_symbols.store(answer.pointer("/capabilities/workspaceSymbolProvider").is_some_and(|provider| !provider.is_null() && provider != &Value::Bool(false)), Ordering::SeqCst);
        if let Some(provider) = answer.pointer("/capabilities/semanticTokensProvider") {
            *self.semantic_legend.lock_safe() = provider.get("legend").and_then(|legend| serde_json::from_value(legend.clone()).ok());
            self.semantic_full.store(provider.get("full").is_some_and(|full| full != &Value::Bool(false)), Ordering::SeqCst);
        }
        self.write(&notification("initialized", json!({})));
        let mut gate = self.gate.lock_safe();
        for message in std::mem::take(&mut gate.queued) {
            self.write(&message);
        }
        gate.ready = true;
    }

    fn write(&self, message: &Value) {
        let bytes = encode_message(message);
        let mut stdin = self.stdin.lock_safe();
        if stdin.write_all(&bytes).and_then(|()| stdin.flush()).is_err() {
            self.alive.store(false, Ordering::SeqCst);
        }
    }

    fn send(&self, message: Value) {
        let mut gate = self.gate.lock_safe();
        if gate.ready {
            self.write(&message);
        } else if self.is_alive() && !push_bounded(&mut gate.queued, message, MAX_QUEUED_MESSAGES) {
            eprintln!("lsp {}: start-up queue full, message dropped", self.name);
        }
    }

    fn register_request(&self, method: &str, params: Value) -> Result<(i64, Receiver<Reply>, Value), String> {
        if !self.is_alive() {
            return Err(format!("{} is not running", self.name));
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = mpsc::channel();
        self.pending.lock_safe().insert(id, sender);
        Ok((id, receiver, json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })))
    }

    fn wait_for_reply(&self, id: i64, receiver: Receiver<Reply>, timeout: Duration) -> Reply {
        let reply = receiver.recv_timeout(timeout).map_err(|_| format!("{} did not answer in time", self.name));
        self.pending.lock_safe().remove(&id);
        reply?
    }

    /// Sends right away, even before `initialize` is done (only `initialize` itself needs that).
    fn request_now(&self, method: &str, params: Value, timeout: Duration) -> Reply {
        let (id, receiver, message) = self.register_request(method, params)?;
        self.write(&message);
        self.wait_for_reply(id, receiver, timeout)
    }

    /// Waits up to five seconds for the answer.
    pub fn request(&self, method: &str, params: Value) -> Reply {
        self.touch();
        let (id, receiver, message) = self.register_request(method, params)?;
        self.send(message);
        self.wait_for_reply(id, receiver, REQUEST_TIMEOUT)
    }

    fn handle_incoming(&self, message: Value) {
        let id = message.get("id").cloned();
        let method = message.get("method").and_then(Value::as_str).map(str::to_string);
        match (method, id) {
            (Some(method), Some(id)) => self.answer_server_request(&method, id, message.get("params")),
            (Some(method), None) => self.handle_notification(&method, message.get("params").cloned().unwrap_or(Value::Null)),
            (None, Some(id)) => self.finish_request(&id, &message),
            (None, None) => {}
        }
    }

    fn answer_server_request(&self, method: &str, id: Value, params: Option<&Value>) {
        let result = match method {
            "workspace/configuration" => configuration_answer(&self.name, params),
            _ => Value::Null,
        };
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    fn handle_notification(&self, method: &str, params: Value) {
        if method != "textDocument/publishDiagnostics" {
            return;
        }
        let Ok(published) = serde_json::from_value::<PublishDiagnosticsParams>(params) else { return };
        let Some(path) = uri_to_path(published.uri.as_str()) else { return };
        let mut all = self.diagnostics.lock_safe();
        let entry = all.entry(normalize_path(&path)).or_default();
        entry.revision += 1;
        entry.items = published.diagnostics;
    }

    fn finish_request(&self, id: &Value, message: &Value) {
        let Some(id) = id.as_i64() else { return };
        let Some(sender) = self.pending.lock_safe().remove(&id) else { return };
        let reply = match message.get("error") {
            Some(error) => Err(error.get("message").and_then(Value::as_str).unwrap_or("server error").to_string()),
            None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
        };
        let _ = sender.send(reply);
    }

    fn fail_all_requests(&self) {
        self.alive.store(false, Ordering::SeqCst);
        for (_, sender) in self.pending.lock_safe().drain() {
            let _ = sender.send(Err(format!("{} stopped", self.name)));
        }
    }

    pub fn open_document(&self, path: &Path, language_id: &str, text: &str) {
        let path = normalize_path(path);
        self.touch();
        self.documents.lock_safe().insert(path.clone(), Document { version: 1, text: text.to_string() });
        let item = json!({ "uri": path_to_uri(&path), "languageId": language_id, "version": 1, "text": text });
        self.send(notification("textDocument/didOpen", json!({ "textDocument": item })));
    }

    /// Sends the full text when it differs from what the server has.
    pub fn sync_document(&self, path: &Path, text: &str) {
        let path = normalize_path(path);
        self.touch();
        let version = {
            let mut documents = self.documents.lock_safe();
            let Some(document) = documents.get_mut(&path) else { return };
            if document.text == text {
                return;
            }
            document.text = text.to_string();
            document.version += 1;
            document.version
        };
        let identifier = json!({ "uri": path_to_uri(&path), "version": version });
        self.send(notification("textDocument/didChange", json!({ "textDocument": identifier, "contentChanges": [{ "text": text }] })));
    }

    pub fn save_document(&self, path: &Path, text: &str) {
        self.sync_document(path, text);
        let identifier = json!({ "uri": path_to_uri(&normalize_path(path)) });
        self.send(notification("textDocument/didSave", json!({ "textDocument": identifier, "text": text })));
    }

    pub fn close_document(&self, path: &Path) {
        let path = normalize_path(path);
        self.touch();
        self.documents.lock_safe().remove(&path);
        self.diagnostics.lock_safe().remove(&path);
        let identifier = json!({ "uri": path_to_uri(&path) });
        self.send(notification("textDocument/didClose", json!({ "textDocument": identifier })));
    }

}

mod requests;
mod helpers;
mod inlay_text;
pub use inlay_text::hint_text;
pub(crate) use helpers::*;
#[cfg(test)]
mod tests;
