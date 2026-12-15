//! Mirai's Debug Adapter Protocol client: message framing, starting an adapter over stdio, and a
//! driver that walks a session through initialize, launch, breakpoints and configurationDone.
//!
//! The driver does no I/O. It takes the adapter's messages, updates the `Session` and the
//! `DebugModel`, and hands back what to send and what changed, so the UI can run it on any executor
//! and the tests can script a whole conversation.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;

use futures::channel::oneshot;
use serde_json::{Value, json};

use crate::model::DebugModel;
use crate::session::{ReplElement, Session, StackFrame, Variable, append_output, output_severity};
use crate::uri::fs_path;

/// One message with its `Content-Length` header.
pub fn encode(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut bytes = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    bytes.extend_from_slice(body.as_bytes());
    bytes
}

/// Splits the adapter's byte stream into messages.
#[derive(Default)]
pub struct Decoder {
    buffer: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole message, `None` while one is still arriving, or an error for a bad header or
    /// body (the bad part is dropped so the stream can go on).
    pub fn next_message(&mut self) -> Option<Result<Value, String>> {
        let end = self.buffer.windows(4).position(|window| window == b"\r\n\r\n")?;
        let header = String::from_utf8_lossy(&self.buffer[..end]).into_owned();
        let length = header.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim().eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().ok()).flatten()
        });
        let Some(length) = length else {
            self.buffer.drain(..end + 4);
            return Some(Err(format!("A debug adapter message had no Content-Length: {header:?}")));
        };
        let start = end + 4;
        if self.buffer.len() < start + length {
            return None;
        }
        let body: Vec<u8> = self.buffer.drain(..start + length).skip(start).collect();
        Some(serde_json::from_slice(&body).map_err(|error| format!("A debug adapter message was not JSON: {error}")))
    }
}

/// How to start the adapter a launch configuration needs.
#[derive(Clone, Debug, PartialEq)]
pub struct AdapterCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// The stdio adapter for a configuration's `type`. A `debugAdapterPath` in the configuration
/// overrides the program. Adapters that speak over a socket or need VS Code's extension host
/// (js-debug, CodeLLDB, Go's dlv, cppvsdbg) are not wired up yet and get a plain explanation.
pub fn adapter_for(configuration: &Value) -> Result<AdapterCommand, String> {
    let kind = configuration["type"].as_str().unwrap_or_default();
    let custom = configuration["debugAdapterPath"].as_str().filter(|path| !path.is_empty()).map(str::to_owned);
    let custom_args: Vec<String> = configuration["debugAdapterArgs"].as_array().map(|args| args.iter().filter_map(|arg| arg.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let (program, args) = match kind {
        "lldb" | "lldb-dap" => ("lldb-dap".to_owned(), Vec::new()),
        "gdb" => ("gdb".to_owned(), vec!["-i".to_owned(), "dap".to_owned()]),
        "debugpy" | "python" => (if cfg!(windows) { "python" } else { "python3" }.to_owned(), vec!["-m".to_owned(), "debugpy.adapter".to_owned()]),
        "" => return Err("The launch configuration has no \"type\".".into()),
        _ if custom.is_some() => (String::new(), Vec::new()),
        other => {
            return Err(format!(
                "Mirai can't start the \"{other}\" debugger yet. It runs adapters that talk over stdin and stdout: lldb, gdb and debugpy, or any adapter named in \"debugAdapterPath\"."
            ));
        }
    };
    Ok(match custom {
        Some(program) => AdapterCommand { program, args: custom_args },
        None => AdapterCommand { program, args },
    })
}

/// A running adapter: messages go in through `send`, and come out on the receiver `start` returns.
pub struct AdapterProcess {
    child: Child,
    stdin: ChildStdin,
}

/// What the reader thread sees on the adapter's stdout.
#[derive(Debug)]
pub enum AdapterOutput {
    Message(Value),
    /// A framing or JSON error; the stream goes on.
    Garbled(String),
    /// stdout closed: the adapter exited or crashed.
    Closed,
}

impl AdapterProcess {
    pub fn start(command: &AdapterCommand, cwd: Option<&std::path::Path>) -> Result<(AdapterProcess, mpsc::Receiver<AdapterOutput>), String> {
        let mut process = Command::new(&command.program);
        process.args(&command.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(cwd) = cwd {
            process.current_dir(cwd);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            process.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = process.spawn().map_err(|error| format!("Couldn't start the debug adapter \"{}\": {error}", command.program))?;
        let stdin = child.stdin.take().ok_or("The debug adapter has no stdin")?;
        let stdout = child.stdout.take().ok_or("The debug adapter has no stdout")?;
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("debug-adapter-reader".into())
            .spawn(move || read_messages(BufReader::new(stdout), &sender))
            .map_err(|error| error.to_string())?;
        Ok((AdapterProcess { child, stdin }, receiver))
    }

    pub fn send(&mut self, message: &Value) -> std::io::Result<()> {
        self.stdin.write_all(&encode(message))?;
        self.stdin.flush()
    }

    pub fn try_exit_code(&mut self) -> Option<i32> {
        self.child.try_wait().ok().flatten().map(|status| status.code().unwrap_or(-1))
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for AdapterProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            self.kill();
        }
    }
}

/// Reads framed messages until the stream ends. Public so tests can feed it any reader.
pub fn read_messages(mut reader: impl Read, sender: &mpsc::Sender<AdapterOutput>) {
    let mut decoder = Decoder::default();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => decoder.push(&chunk[..read]),
        }
        while let Some(message) = decoder.next_message() {
            let output = match message {
                Ok(message) => AdapterOutput::Message(message),
                Err(error) => AdapterOutput::Garbled(error),
            };
            if sender.send(output).is_err() {
                return;
            }
        }
    }
    let _ = sender.send(AdapterOutput::Closed);
}

/// What the driver tells the UI after a message.
#[derive(Clone, Debug, PartialEq)]
pub enum DebugEvent {
    /// The adapter answered `initialize`; its capabilities are on the session.
    Initialized,
    /// Breakpoints were sent, and the adapter's answer (verified, moved lines) is in the model.
    BreakpointsChanged,
    /// The program is running after `configurationDone`.
    Started,
    Stopped { thread_id: Option<i64>, reason: String },
    Continued { thread_id: Option<i64> },
    ThreadsChanged,
    StackTrace { thread_id: i64 },
    Variables { reference: i64, variables: Vec<Variable> },
    Output,
    /// The program exited with this code.
    Exited { code: i64 },
    /// The session is over; the adapter can be stopped.
    Terminated,
    /// A request failed; the text is for the user.
    Error(String),
}

#[derive(Clone, Debug)]
enum Purpose {
    Initialize,
    Launch,
    SetBreakpoints { ids: Vec<String> },
    SetFunctionBreakpoints { ids: Vec<String> },
    SetExceptionBreakpoints,
    ConfigurationDone,
    Threads,
    StackTrace { thread_id: i64 },
    Variables { reference: i64 },
    Step,
    Disconnect,
}

/// Walks one session through the protocol.
pub struct Driver {
    pub session: Session,
    pub repl: Vec<ReplElement>,
    purposes: HashMap<i64, Purpose>,
    launch_sent: bool,
    /// Requests of the configuration phase still waiting for an answer.
    configuring: usize,
    configuration_done_sent: bool,
}

impl Driver {
    pub fn new(session: Session) -> Driver {
        Driver { session, repl: Vec::new(), purposes: HashMap::new(), launch_sent: false, configuring: 0, configuration_done_sent: false }
    }

    fn request(&mut self, command: &str, arguments: Value, purpose: Purpose, out: &mut Vec<Value>) {
        // The driver reads the response itself, so the reply channel's receiver is not kept.
        let (reply, _) = oneshot::channel();
        let message = self.session.request(command, arguments, reply);
        if let Some(seq) = message["seq"].as_i64() {
            self.purposes.insert(seq, purpose);
        }
        out.push(message);
    }

    /// The first message: `initialize`.
    pub fn start(&mut self) -> Vec<Value> {
        let mut out = Vec::new();
        let adapter_id = self.session.session_type().to_owned();
        let arguments = json!({
            "clientID": "mirai",
            "clientName": "Mirai",
            "adapterID": adapter_id,
            "locale": "en",
            "pathFormat": "path",
            "linesStartAt1": true,
            "columnsStartAt1": true,
            "supportsVariableType": true,
            "supportsVariablePaging": true,
            "supportsRunInTerminalRequest": false,
            "supportsProgressReporting": false,
            "supportsInvalidatedEvent": false,
            "supportsStartDebuggingRequest": false,
        });
        self.request("initialize", arguments, Purpose::Initialize, &mut out);
        out
    }

    /// Handles one message from the adapter. Returns what to send back and what changed.
    pub fn handle(&mut self, message: &Value, model: &mut DebugModel) -> (Vec<Value>, Vec<DebugEvent>) {
        let mut out = Vec::new();
        let mut events = Vec::new();
        match message["type"].as_str() {
            Some("response") => self.on_response(message, model, &mut out, &mut events),
            Some("event") => self.on_event(message, model, &mut out, &mut events),
            Some("request") => self.on_reverse_request(message, &mut out),
            _ => {}
        }
        (out, events)
    }

    /// The adapter process is gone.
    pub fn adapter_exited(&mut self) -> Vec<DebugEvent> {
        self.session.exited = true;
        self.session.cancel_pending();
        self.purposes.clear();
        match self.session.terminated {
            true => Vec::new(),
            false => {
                self.session.terminated = true;
                vec![DebugEvent::Terminated]
            }
        }
    }

    fn on_response(&mut self, response: &Value, model: &mut DebugModel, out: &mut Vec<Value>, events: &mut Vec<DebugEvent>) {
        self.session.accept_response(response);
        let Some(purpose) = response["request_seq"].as_i64().and_then(|seq| self.purposes.remove(&seq)) else { return };
        let success = response["success"] == true;
        let body = &response["body"];
        if !success {
            let message = crate::session::response_error(response);
            let text = message["message"].as_str().filter(|text| !text.is_empty()).unwrap_or("The request failed").to_owned();
            match purpose {
                Purpose::Initialize | Purpose::Launch => {
                    events.push(DebugEvent::Error(text));
                    self.disconnect_into(out);
                }
                Purpose::SetBreakpoints { .. } | Purpose::SetFunctionBreakpoints { .. } | Purpose::SetExceptionBreakpoints => {
                    events.push(DebugEvent::Error(text));
                    self.configured_one(out);
                }
                Purpose::Disconnect => {}
                _ => events.push(DebugEvent::Error(text)),
            }
            return;
        }
        match purpose {
            Purpose::Initialize => {
                self.session.capabilities = if body.is_object() { body.clone() } else { json!({}) };
                self.session.initialized = true;
                if let Some(filters) = self.session.capabilities["exceptionBreakpointFilters"].as_array() {
                    let filters = filters.clone();
                    model.set_exception_breakpoints_for_session(&self.session.id, &filters);
                }
                events.push(DebugEvent::Initialized);
                let command = match self.session.configuration["request"].as_str() {
                    Some("attach") => "attach",
                    _ => "launch",
                };
                let mut arguments = self.session.configuration.clone();
                if self.session.no_debug() {
                    arguments["noDebug"] = json!(true);
                }
                self.launch_sent = true;
                self.request(command, arguments, Purpose::Launch, out);
                if self.session.initialized_event_pending {
                    self.session.initialized_event_pending = false;
                    self.configure(model, out);
                }
            }
            Purpose::Launch => {}
            Purpose::SetBreakpoints { ids } | Purpose::SetFunctionBreakpoints { ids } => {
                let answered = body["breakpoints"].as_array().cloned().unwrap_or_default();
                let pairs: Vec<(String, Value)> = ids.into_iter().zip(answered).collect();
                let capabilities = self.session.capabilities.clone();
                model.set_breakpoint_session_data(&self.session.id, &capabilities, Some(&pairs));
                events.push(DebugEvent::BreakpointsChanged);
                self.configured_one(out);
            }
            Purpose::SetExceptionBreakpoints => self.configured_one(out),
            Purpose::ConfigurationDone => {
                self.session.configuration_done = true;
                events.push(DebugEvent::Started);
            }
            Purpose::Threads => {
                let threads = body["threads"].as_array().cloned().unwrap_or_default();
                self.session.set_threads(&threads);
                events.push(DebugEvent::ThreadsChanged);
            }
            Purpose::StackTrace { thread_id } => {
                let frames: Vec<StackFrame> = body["stackFrames"].as_array().map(|frames| frames.iter().map(stack_frame).collect()).unwrap_or_default();
                let total = body["totalFrames"].as_u64();
                if let Some(thread) = self.session.thread_mut(thread_id) {
                    thread.total_frames = total.filter(|total| *total > frames.len() as u64);
                    thread.frames = frames;
                }
                events.push(DebugEvent::StackTrace { thread_id });
            }
            Purpose::Variables { reference } => {
                let variables = body["variables"].as_array().map(|variables| variables.iter().map(Variable::from_dap).collect()).unwrap_or_default();
                events.push(DebugEvent::Variables { reference, variables });
            }
            Purpose::Step | Purpose::Disconnect => {}
        }
    }

    fn on_event(&mut self, event: &Value, model: &mut DebugModel, out: &mut Vec<Value>, events: &mut Vec<DebugEvent>) {
        let body = &event["body"];
        match event["event"].as_str().unwrap_or_default() {
            "initialized" => match self.launch_sent {
                true => self.configure(model, out),
                false => self.session.initialized_event_pending = true,
            },
            "stopped" => {
                self.session.stop_threads(body);
                let thread_id = body["threadId"].as_i64();
                events.push(DebugEvent::Stopped { thread_id, reason: body["reason"].as_str().unwrap_or_default().to_owned() });
                self.request("threads", Value::Null, Purpose::Threads, out);
                if let Some(thread_id) = thread_id {
                    self.request_stack_trace(thread_id, out);
                }
            }
            "continued" => {
                let thread_id = if body["allThreadsContinued"] == false { body["threadId"].as_i64() } else { None };
                self.session.continue_threads(thread_id);
                events.push(DebugEvent::Continued { thread_id });
            }
            "thread" => self.request("threads", Value::Null, Purpose::Threads, out),
            "output" => {
                let category = body["category"].as_str();
                if category == Some("telemetry") {
                    return;
                }
                let source = body["source"]["path"].as_str().map(|path| (path.to_owned(), body["line"].as_u64().unwrap_or(0) as u32));
                let text = body["output"].as_str().unwrap_or_default();
                append_output(&mut self.repl, &self.session.id, text, output_severity(category), source);
                events.push(DebugEvent::Output);
            }
            "exited" => events.push(DebugEvent::Exited { code: body["exitCode"].as_i64().unwrap_or(0) }),
            "terminated" => {
                if !self.session.terminated {
                    self.session.terminated = true;
                    events.push(DebugEvent::Terminated);
                    self.disconnect_into(out);
                }
            }
            "loadedSource" => self.session.accept_loaded_source(body),
            _ => {}
        }
    }

    /// Mirai answers no reverse request yet: `runInTerminal` and `startDebugging` get a plain refusal,
    /// so the adapter can fall back to its own console.
    fn on_reverse_request(&mut self, request: &Value, out: &mut Vec<Value>) {
        let command = request["command"].as_str().unwrap_or_default();
        let response = json!({
            "type": "response",
            "request_seq": request["seq"],
            "command": command,
            "success": false,
            "message": format!("Mirai doesn't support \"{command}\" yet."),
        });
        out.push(self.session.number(response));
    }

    /// After `initialized`: breakpoints per file, function breakpoints, exception filters, then
    /// `configurationDone` once all of them have answered.
    fn configure(&mut self, model: &DebugModel, out: &mut Vec<Value>) {
        let activated = model.breakpoints_activated;
        let mut by_file: BTreeMap<String, (Value, Vec<String>, Vec<Value>)> = BTreeMap::new();
        for breakpoint in &model.breakpoints {
            let entry = by_file.entry(breakpoint.uri_string()).or_insert_with(|| (breakpoint.uri.clone(), Vec::new(), Vec::new()));
            if activated && breakpoint.base.enabled {
                entry.1.push(breakpoint.id().to_owned());
                entry.2.push(breakpoint.to_dap());
            }
        }
        for (_, (uri, ids, breakpoints)) in by_file {
            let path = fs_path(&uri);
            let lines: Vec<Value> = breakpoints.iter().map(|breakpoint| breakpoint["line"].clone()).collect();
            let arguments = json!({ "source": { "path": path, "name": source_name(&path) }, "breakpoints": breakpoints, "lines": lines, "sourceModified": false });
            self.configuring += 1;
            self.request("setBreakpoints", arguments, Purpose::SetBreakpoints { ids }, out);
        }
        if self.session.capabilities["supportsFunctionBreakpoints"] == true {
            let (ids, breakpoints): (Vec<String>, Vec<Value>) =
                model.function_breakpoints.iter().filter(|breakpoint| activated && breakpoint.base.enabled).map(|breakpoint| (breakpoint.base.id.clone(), breakpoint.to_dap())).unzip();
            if !ids.is_empty() {
                self.configuring += 1;
                self.request("setFunctionBreakpoints", json!({ "breakpoints": breakpoints }), Purpose::SetFunctionBreakpoints { ids }, out);
            }
        }
        if self.session.capabilities["exceptionBreakpointFilters"].is_array() {
            let filters: Vec<String> = model.exception_breakpoints_for(Some(&self.session.id)).filter(|breakpoint| activated && breakpoint.base.enabled).map(|breakpoint| breakpoint.filter.clone()).collect();
            self.configuring += 1;
            self.request("setExceptionBreakpoints", json!({ "filters": filters }), Purpose::SetExceptionBreakpoints, out);
        }
        if self.configuring == 0 {
            self.configuration_done(out);
        }
    }

    fn configured_one(&mut self, out: &mut Vec<Value>) {
        self.configuring = self.configuring.saturating_sub(1);
        if self.configuring == 0 && !self.configuration_done_sent {
            self.configuration_done(out);
        }
    }

    fn configuration_done(&mut self, out: &mut Vec<Value>) {
        self.configuration_done_sent = true;
        if self.session.capabilities["supportsConfigurationDoneRequest"] == true {
            self.request("configurationDone", Value::Null, Purpose::ConfigurationDone, out);
        } else {
            self.session.configuration_done = true;
        }
    }

    /// Sends one file's breakpoints again after the user changed them mid-session.
    pub fn update_file_breakpoints(&mut self, model: &DebugModel, uri: &str) -> Vec<Value> {
        let mut out = Vec::new();
        if !self.configuration_done_sent || self.session.terminated {
            return out;
        }
        let mut ids = Vec::new();
        let mut breakpoints = Vec::new();
        let mut path = None;
        for breakpoint in model.breakpoints_in(uri) {
            path.get_or_insert_with(|| fs_path(&breakpoint.uri));
            if model.breakpoints_activated && breakpoint.base.enabled {
                ids.push(breakpoint.id().to_owned());
                breakpoints.push(breakpoint.to_dap());
            }
        }
        let path = path.or_else(|| crate::uri::file_path_of(uri)).unwrap_or_default();
        let arguments = json!({ "source": { "path": path, "name": source_name(&path) }, "breakpoints": breakpoints, "sourceModified": false });
        self.request("setBreakpoints", arguments, Purpose::SetBreakpoints { ids }, &mut out);
        out
    }

    fn request_stack_trace(&mut self, thread_id: i64, out: &mut Vec<Value>) {
        self.request("stackTrace", json!({ "threadId": thread_id, "startFrame": 0, "levels": 20 }), Purpose::StackTrace { thread_id }, out);
    }

    pub fn stack_trace(&mut self, thread_id: i64) -> Vec<Value> {
        let mut out = Vec::new();
        self.request_stack_trace(thread_id, &mut out);
        out
    }

    /// The children of a scope or variable.
    pub fn variables(&mut self, reference: i64) -> Vec<Value> {
        let mut out = Vec::new();
        self.request("variables", json!({ "variablesReference": reference }), Purpose::Variables { reference }, &mut out);
        out
    }

    /// `continue`, `next`, `stepIn`, `stepOut` or `pause` on a thread.
    pub fn step(&mut self, command: &str, thread_id: i64) -> Vec<Value> {
        let mut out = Vec::new();
        self.request(command, json!({ "threadId": thread_id }), Purpose::Step, &mut out);
        if command != "pause" {
            let all = command == "continue";
            self.session.continue_threads(if all { None } else { Some(thread_id) });
        }
        out
    }

    /// Ends the session and the program.
    pub fn stop(&mut self) -> Vec<Value> {
        let mut out = Vec::new();
        self.disconnect_into(&mut out);
        out
    }

    fn disconnect_into(&mut self, out: &mut Vec<Value>) {
        if self.purposes.values().any(|purpose| matches!(purpose, Purpose::Disconnect)) || self.session.exited {
            return;
        }
        let terminate = self.session.configuration["request"] != "attach";
        self.request("disconnect", json!({ "restart": false, "terminateDebuggee": terminate }), Purpose::Disconnect, out);
    }
}

fn source_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}

fn stack_frame(frame: &Value) -> StackFrame {
    let line = frame["line"].as_u64().unwrap_or(0) as u32;
    let column = frame["column"].as_u64().unwrap_or(0) as u32;
    StackFrame {
        id: frame["id"].as_i64().unwrap_or_default(),
        name: frame["name"].as_str().unwrap_or_default().to_owned(),
        source: frame["source"].clone(),
        line,
        column,
        end_line: frame["endLine"].as_u64().map(|line| line as u32).unwrap_or(line),
        end_column: frame["endColumn"].as_u64().map(|column| column as u32).unwrap_or(column),
        presentation_hint: frame["presentationHint"].as_str().map(str::to_owned),
        can_restart: frame["canRestart"] == true,
        instruction_pointer_reference: frame["instructionPointerReference"].as_str().map(str::to_owned),
    }
}

#[cfg(test)]
mod tests;
