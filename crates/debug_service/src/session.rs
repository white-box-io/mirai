//! One live debug session: the DAP driver, the adapter connection and pending requests.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::Receiver;

use futures::channel::oneshot;
use serde_json::{Value, json};
use vscode_debug::dap::{AdapterOutput, DebugEvent as DapEvent, Driver};
use vscode_debug::model::{DebugModel, WatchExpression};
use vscode_debug::session::{Session, StackFrame, Thread, Variable, response_error};

use crate::events::{DebugEvent, Reply, Scope, WatchResult};
use crate::transport::{AdapterConnection, ChildConnector};

#[derive(Default)]
pub(crate) struct StepResult {
    pub events: Vec<DebugEvent>,
    pub initialized: bool,
    pub breakpoints_changed: bool,
    /// The configuration of a child session requested through `startDebugging`.
    pub child_config: Option<Value>,
}

enum DirectQuery {
    Threads(Reply<Vec<Thread>>),
    Scopes(Reply<Vec<Scope>>),
    Variables(Reply<Vec<Variable>>),
    Evaluate { name: String, reply: Reply<Variable> },
    Watch { batch: u64, index: usize },
    ExceptionFilters(Reply<()>),
}

struct WatchBatch {
    entries: Vec<(String, String)>,
    results: Vec<Option<WatchResult>>,
    remaining: usize,
    reply: Reply<Vec<WatchResult>>,
}

pub(crate) struct LiveSession {
    pub generation: u64,
    driver: Driver,
    adapter: Box<dyn AdapterConnection>,
    child_connector: Option<ChildConnector>,
    child_started: bool,
    ended: bool,
    direct: HashMap<i64, DirectQuery>,
    frame_replies: HashMap<i64, VecDeque<Reply<Vec<StackFrame>>>>,
    watch_batches: HashMap<u64, WatchBatch>,
    next_batch: u64,
    pending_stop: Option<(Option<i64>, String)>,
}

impl LiveSession {
    pub fn new(generation: u64, config: Value, adapter: Box<dyn AdapterConnection>, child_connector: Option<ChildConnector>) -> Self {
        let id = format!("debug-{generation}");
        let session = Session::new(id, 0, config.clone(), config, None, json!({}));
        LiveSession {
            generation,
            driver: Driver::new(session),
            adapter,
            child_connector,
            child_started: false,
            ended: false,
            direct: HashMap::new(),
            frame_replies: HashMap::new(),
            watch_batches: HashMap::new(),
            next_batch: 1,
            pending_stop: None,
        }
    }

    pub fn is_ended(&self) -> bool {
        self.ended
    }

    pub fn start(&mut self) -> Result<(), String> {
        let messages = self.driver.start();
        self.send_all(messages)
    }

    pub fn adapter_message(&mut self, message: &Value, model: &mut DebugModel) -> StepResult {
        if message["type"] == "request" && message["command"] == "startDebugging" {
            return self.on_start_debugging(message);
        }
        let response_seq = (message["type"] == "response").then(|| message["request_seq"].as_i64()).flatten();
        let output = if message["type"] == "event" && message["event"] == "output" && message["body"]["category"] != "telemetry" {
            Some((message["body"]["category"].as_str().unwrap_or("console").to_owned(), message["body"]["output"].as_str().unwrap_or_default().to_owned()))
        } else {
            None
        };
        let (out, dap_events) = self.driver.handle(message, model);
        let mut result = StepResult::default();
        if let Err(error) = self.send_all(out) {
            result.events.push(DebugEvent::Output { category: "stderr".into(), text: error });
            self.end(&mut result.events);
            return result;
        }
        if let Some(seq) = response_seq
            && let Some(query) = self.direct.remove(&seq)
        {
            self.finish_direct(query, message);
        }
        for event in dap_events {
            self.on_dap_event(event, output.as_ref(), &mut result);
        }
        result
    }

    pub fn adapter_closed(&mut self, _model: &mut DebugModel) -> StepResult {
        let mut result = StepResult::default();
        let events = self.driver.adapter_exited();
        for event in events {
            self.on_dap_event(event, None, &mut result);
        }
        self.end(&mut result.events);
        result
    }

    pub fn stop(&mut self) -> StepResult {
        let mut result = StepResult::default();
        let out = self.driver.stop();
        let _ = self.send_all(out);
        self.end(&mut result.events);
        result
    }

    /// Opens a second connection to the same adapter server for the child session.
    pub fn connect_child(&self) -> Result<(Box<dyn AdapterConnection>, Receiver<AdapterOutput>), String> {
        if !self.child_started {
            return Err("No child debug session was requested.".into());
        }
        let connector = self.child_connector.as_ref().ok_or("This debug adapter can't open child sessions.")?;
        connector()
    }

    fn on_start_debugging(&mut self, message: &Value) -> StepResult {
        let mut result = StepResult::default();
        let config = start_debugging_config(message);
        let failure = if self.child_started {
            Some("Mirai already has a child debug session.")
        } else if self.child_connector.is_none() {
            Some("This debug adapter can't open child sessions.")
        } else if config.is_none() {
            Some("The startDebugging request had no launch configuration.")
        } else {
            None
        };
        if let Some(error) = failure {
            let response = self.reverse_response(message, false, Some(error));
            if let Err(error) = self.send_all(vec![response]) {
                result.events.push(DebugEvent::Output { category: "stderr".into(), text: error });
                self.end(&mut result.events);
            }
            return result;
        }
        self.child_started = true;
        let response = self.reverse_response(message, true, None);
        if let Err(error) = self.send_all(vec![response]) {
            result.events.push(DebugEvent::Output { category: "stderr".into(), text: error });
            self.end(&mut result.events);
            return result;
        }
        result.child_config = config;
        result
    }

    fn reverse_response(&mut self, request: &Value, success: bool, error: Option<&str>) -> Value {
        let mut response = json!({
            "type": "response",
            "request_seq": request["seq"],
            "command": request["command"],
            "success": success,
        });
        if let Some(error) = error {
            response["message"] = json!(error);
        }
        self.driver.session.number(response)
    }

    pub fn update_file_breakpoints(&mut self, model: &DebugModel, file_uri: &str) -> Result<bool, String> {
        let messages = self.driver.update_file_breakpoints(model, file_uri);
        if messages.is_empty() {
            return Ok(false);
        }
        self.send_all(messages)?;
        Ok(true)
    }

    pub fn command_step(&mut self, command: &str, thread: i64) -> Result<(), String> {
        let messages = self.driver.step(command, thread);
        self.send_all(messages)
    }

    pub fn stack_frames(&mut self, thread: i64, reply: Reply<Vec<StackFrame>>) {
        let messages = self.driver.stack_trace(thread);
        self.frame_replies.entry(thread).or_default().push_back(reply);
        if let Err(error) = self.send_all(messages) {
            if let Some(reply) = self.frame_replies.get_mut(&thread).and_then(VecDeque::pop_back) {
                let _ = reply.send(Err(error));
            }
        }
    }

    pub fn threads(&mut self, reply: Reply<Vec<Thread>>) {
        self.send_query("threads", Value::Null, DirectQuery::Threads(reply));
    }

    pub fn scopes(&mut self, frame: i64, reply: Reply<Vec<Scope>>) {
        self.send_query("scopes", json!({ "frameId": frame }), DirectQuery::Scopes(reply));
    }

    pub fn variables(&mut self, reference: i64, reply: Reply<Vec<Variable>>) {
        self.send_query("variables", json!({ "variablesReference": reference }), DirectQuery::Variables(reply));
    }

    pub fn evaluate(&mut self, expression: &str, frame: Option<i64>, context: &str, reply: Reply<Variable>) {
        let mut arguments = json!({ "expression": expression, "context": context });
        if let Some(frame) = frame {
            arguments["frameId"] = json!(frame);
        }
        let query = DirectQuery::Evaluate { name: expression.to_owned(), reply };
        self.send_query("evaluate", arguments, query);
    }

    pub fn evaluate_watches(&mut self, frame: i64, watches: &[WatchExpression], reply: Reply<Vec<WatchResult>>) {
        if watches.is_empty() {
            let _ = reply.send(Ok(Vec::new()));
            return;
        }
        let batch_id = self.next_batch;
        self.next_batch += 1;
        let entries: Vec<(String, String)> = watches.iter().map(|watch| (watch.id.clone(), watch.name.clone())).collect();
        let count = entries.len();
        self.watch_batches.insert(
            batch_id,
            WatchBatch { entries, results: vec![None; count], remaining: count, reply },
        );
        for (index, watch) in watches.iter().enumerate() {
            let arguments = json!({ "expression": watch.name, "frameId": frame, "context": "watch" });
            let (sender, _) = oneshot::channel();
            let message = self.driver.session.request("evaluate", arguments, sender);
            let Some(seq) = message["seq"].as_i64() else { continue };
            self.direct.insert(seq, DirectQuery::Watch { batch: batch_id, index });
            if let Err(error) = self.adapter.send(&message) {
                self.direct.remove(&seq);
                self.complete_watch(batch_id, index, watch_result_error(&watch.id, &watch.name, error));
            }
        }
    }

    pub fn update_exception_filters(&mut self, filters: Vec<String>, reply: Reply<()>) {
        if !self.driver.session.configuration_done {
            let _ = reply.send(Ok(()));
            return;
        }
        self.send_query("setExceptionBreakpoints", json!({ "filters": filters }), DirectQuery::ExceptionFilters(reply));
    }

    fn send_all(&mut self, messages: Vec<Value>) -> Result<(), String> {
        for message in messages {
            self.adapter.send(&message)?;
        }
        Ok(())
    }

    fn send_query(&mut self, command: &str, arguments: Value, query: DirectQuery) {
        let (sender, _) = oneshot::channel();
        let message = self.driver.session.request(command, arguments, sender);
        let Some(seq) = message["seq"].as_i64() else {
            self.fail_query(query, "Couldn't number the debug request.");
            return;
        };
        self.direct.insert(seq, query);
        if let Err(error) = self.adapter.send(&message) {
            if let Some(query) = self.direct.remove(&seq) {
                self.fail_query(query, &error);
            }
        }
    }

    fn finish_direct(&mut self, query: DirectQuery, message: &Value) {
        let success = message["success"] == true;
        let body = &message["body"];
        let error = || response_error(message)["message"].as_str().unwrap_or("Debug request failed").to_owned();
        match query {
            DirectQuery::Watch { batch, index } => {
                let (id, name) = self.watch_batches.get(&batch).and_then(|batch| batch.entries.get(index)).cloned().unwrap_or_default();
                let result = if success {
                    let variable = parse_evaluation(body, &name);
                    WatchResult { id, name, value: Some(variable.value), type_name: variable.type_name, error: None }
                } else {
                    watch_result_error(&id, &name, error())
                };
                self.complete_watch(batch, index, result);
            }
            DirectQuery::Threads(reply) => {
                if !success {
                    let _ = reply.send(Err(error()));
                    return;
                }
                let threads = body["threads"].as_array().cloned().unwrap_or_default();
                self.driver.session.set_threads(&threads);
                let _ = reply.send(Ok(self.driver.session.threads.clone()));
            }
            DirectQuery::Scopes(reply) => {
                if !success {
                    let _ = reply.send(Err(error()));
                    return;
                }
                let _ = reply.send(Ok(parse_scopes(body)));
            }
            DirectQuery::Variables(reply) => {
                if !success {
                    let _ = reply.send(Err(error()));
                    return;
                }
                let variables = body["variables"].as_array().into_iter().flatten().map(Variable::from_dap).collect();
                let _ = reply.send(Ok(variables));
            }
            DirectQuery::Evaluate { name, reply } => {
                if !success {
                    let _ = reply.send(Err(error()));
                    return;
                }
                let _ = reply.send(Ok(parse_evaluation(body, &name)));
            }
            DirectQuery::ExceptionFilters(reply) => {
                let _ = reply.send(if success { Ok(()) } else { Err(error()) });
            }
        }
    }

    fn fail_query(&mut self, query: DirectQuery, message: &str) {
        let text = message.to_owned();
        match query {
            DirectQuery::Watch { batch, index } => {
                let (id, name) = self.watch_batches.get(&batch).and_then(|batch| batch.entries.get(index)).cloned().unwrap_or_default();
                self.complete_watch(batch, index, watch_result_error(&id, &name, text));
            }
            DirectQuery::Threads(reply) => { let _ = reply.send(Err(text)); }
            DirectQuery::Scopes(reply) => { let _ = reply.send(Err(text)); }
            DirectQuery::Variables(reply) => { let _ = reply.send(Err(text)); }
            DirectQuery::Evaluate { reply, .. } => { let _ = reply.send(Err(text)); }
            DirectQuery::ExceptionFilters(reply) => { let _ = reply.send(Err(text)); }
        }
    }

    fn complete_watch(&mut self, batch_id: u64, index: usize, result: WatchResult) {
        let Some(batch) = self.watch_batches.get_mut(&batch_id) else { return };
        if matches!(batch.results.get(index), Some(Some(_))) {
            return;
        }
        if index < batch.results.len() {
            batch.results[index] = Some(result);
            batch.remaining = batch.remaining.saturating_sub(1);
        }
        if batch.remaining > 0 {
            return;
        }
        let Some(batch) = self.watch_batches.remove(&batch_id) else { return };
        let results: Vec<WatchResult> = batch.results.into_iter().flatten().collect();
        let _ = batch.reply.send(Ok(results));
    }

    fn on_dap_event(&mut self, event: DapEvent, output: Option<&(String, String)>, result: &mut StepResult) {
        match event {
            DapEvent::Initialized => result.initialized = true,
            DapEvent::BreakpointsChanged => result.breakpoints_changed = true,
            DapEvent::Stopped { thread_id, reason } => match thread_id {
                Some(_) => self.pending_stop = Some((thread_id, reason)),
                None => result.events.push(DebugEvent::Stopped { thread: None, reason, file: None, line: None }),
            },
            DapEvent::Continued { thread_id } => result.events.push(DebugEvent::Continued { thread: thread_id }),
            DapEvent::StackTrace { thread_id } => {
                self.on_stack_trace(thread_id, result);
            }
            DapEvent::Output => {
                if let Some((category, text)) = output {
                    result.events.push(DebugEvent::Output { category: category.clone(), text: text.clone() });
                }
            }
            DapEvent::Terminated => self.end(&mut result.events),
            DapEvent::Error(text) => {
                if let Some((thread, reason)) = self.pending_stop.take() {
                    result.events.push(DebugEvent::Stopped { thread, reason, file: None, line: None });
                }
                result.events.push(DebugEvent::Output { category: "stderr".into(), text });
            }
            DapEvent::ThreadsChanged | DapEvent::Variables { .. } | DapEvent::Started | DapEvent::Exited { .. } => {}
        }
    }

    fn on_stack_trace(&mut self, thread_id: i64, result: &mut StepResult) {
        let frames = self.driver.session.thread(thread_id).map(|thread| thread.frames.clone()).unwrap_or_default();
        if let Some(queue) = self.frame_replies.get_mut(&thread_id)
            && let Some(reply) = queue.pop_front()
        {
            let _ = reply.send(Ok(frames.clone()));
        }
        let Some((thread, reason)) = self.pending_stop.take() else { return };
        if thread.is_some() && thread != Some(thread_id) {
            self.pending_stop = Some((thread, reason));
            return;
        }
        let frame = frames.first();
        let file = frame.and_then(|frame| frame.path().map(str::to_owned));
        let line = frame.map(|frame| frame.line);
        result.events.push(DebugEvent::Stopped { thread: thread.or(Some(thread_id)), reason, file, line });
    }

    fn end(&mut self, events: &mut Vec<DebugEvent>) {
        if self.ended {
            return;
        }
        self.ended = true;
        self.adapter.close();
        self.fail_pending("Debug session terminated");
        if let Some((thread, reason)) = self.pending_stop.take() {
            events.push(DebugEvent::Stopped { thread, reason, file: None, line: None });
        }
        events.push(DebugEvent::Terminated);
    }

    fn fail_pending(&mut self, message: &str) {
        let direct: Vec<DirectQuery> = self.direct.drain().map(|(_, query)| query).collect();
        for query in direct {
            self.fail_query(query, message);
        }
        for (_, mut queue) in self.frame_replies.drain() {
            while let Some(reply) = queue.pop_front() {
                let _ = reply.send(Err(message.to_owned()));
            }
        }
        for (_, batch) in self.watch_batches.drain() {
            let _ = batch.reply.send(Err(message.to_owned()));
        }
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        if !self.ended {
            self.adapter.close();
        }
    }
}

fn parse_scopes(body: &Value) -> Vec<Scope> {
    body["scopes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|scope| Scope {
            name: scope["name"].as_str().unwrap_or_default().to_owned(),
            variables_reference: scope["variablesReference"].as_i64().unwrap_or(0),
            expensive: scope["expensive"] == true,
            named_variables: scope["namedVariables"].as_u64(),
            indexed_variables: scope["indexedVariables"].as_u64(),
        })
        .collect()
}

fn parse_evaluation(body: &Value, name: &str) -> Variable {
    let value = json!({
        "name": name,
        "value": body["result"],
        "type": body["type"],
        "variablesReference": body["variablesReference"],
        "namedVariables": body["namedVariables"],
        "indexedVariables": body["indexedVariables"],
        "presentationHint": body["presentationHint"],
        "evaluateName": body["evaluateName"],
    });
    Variable::from_dap(&value)
}

fn watch_result_error(id: &str, name: &str, error: String) -> WatchResult {
    WatchResult { id: id.to_owned(), name: name.to_owned(), value: None, type_name: None, error: Some(error) }
}

fn start_debugging_config(message: &Value) -> Option<Value> {
    let arguments = &message["arguments"];
    let mut config = arguments["configuration"].clone();
    if !config.is_object() {
        return None;
    }
    if config["request"].as_str().is_none()
        && let Some(request) = arguments["request"].as_str()
    {
        config["request"] = json!(request);
    }
    Some(config)
}
