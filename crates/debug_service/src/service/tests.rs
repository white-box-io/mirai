//! Tests with an in-process fake DAP adapter peer.

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;
use crate::breakpoints::Breakpoint;
use crate::events::{DebugEvent, Request};
use crate::transport::{AdapterConnection, AdapterLauncher, AdapterStart, ChildConnector};
use vscode_debug::dap::AdapterOutput;

fn wait<T>(request: Request<T>) -> Result<T, String> {
    futures::executor::block_on(request).map_err(|_| "Debug service stopped".to_owned())?
}

fn temp_project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("mirai-debug-service-{name}-{}", vscode_debug::model::generate_uuid()));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn wait_for(service: &DebugService, seen: &mut Vec<DebugEvent>, what: &str, predicate: impl Fn(&DebugEvent) -> bool) -> DebugEvent {
    if let Some(index) = seen.iter().position(&predicate) {
        return seen.remove(index);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for {what}; seen: {seen:?}");
        match service.recv_timeout(remaining) {
            Ok(event) if predicate(&event) => return event,
            Ok(event) => seen.push(event),
            Err(error) => panic!("waiting for {what}: {error}; seen: {seen:?}"),
        }
    }
}

struct FakeConnection {
    sender: Option<mpsc::Sender<Value>>,
    log: Option<Arc<Mutex<Vec<Value>>>>,
}

impl AdapterConnection for FakeConnection {
    fn send(&mut self, message: &Value) -> Result<(), String> {
        if let Some(log) = &self.log {
            log.lock().unwrap().push(message.clone());
        }
        match self.sender.as_ref() {
            Some(sender) => sender.send(message.clone()).map_err(|error| error.to_string()),
            None => Err("fake adapter is closed".into()),
        }
    }

    fn close(&mut self) {
        self.sender = None;
    }
}

fn respond(out: &mpsc::Sender<AdapterOutput>, seq: &mut u64, request: &Value, body: Value, success: bool) {
    let response = json!({
        "type": "response",
        "seq": *seq,
        "request_seq": request["seq"],
        "command": request["command"],
        "success": success,
        "message": if success { Value::Null } else { json!("fake adapter failure") },
        "body": body,
    });
    *seq += 1;
    let _ = out.send(AdapterOutput::Message(response));
}

fn send_event(out: &mpsc::Sender<AdapterOutput>, seq: &mut u64, event: &str, body: Value) {
    let message = json!({ "type": "event", "seq": *seq, "event": event, "body": body });
    *seq += 1;
    let _ = out.send(AdapterOutput::Message(message));
}

#[derive(Clone, Copy)]
struct FakeSettings {
    thread_id: i64,
    start_line: u32,
    ready_output: &'static str,
}

impl FakeSettings {
    fn main() -> Self {
        FakeSettings { thread_id: 7, start_line: 12, ready_output: "fake ready\n" }
    }

    fn child() -> Self {
        FakeSettings { thread_id: 8, start_line: 12, ready_output: "child ready\n" }
    }
}

fn fake_adapter(from_service: mpsc::Receiver<Value>, out: mpsc::Sender<AdapterOutput>, source_file: String, settings: FakeSettings) {
    let mut seq = 1u64;
    let mut current_line = settings.start_line;
    let thread_id = settings.thread_id;
    while let Ok(message) = from_service.recv() {
        let command = message["command"].as_str().unwrap_or_default().to_owned();
        match command.as_str() {
            "initialize" => {
                let capabilities = json!({
                    "supportsConfigurationDoneRequest": true,
                    "supportsConditionalBreakpoints": true,
                    "supportsHitConditionalBreakpoints": true,
                    "supportsLogPoints": true,
                    "exceptionBreakpointFilters": [
                        { "filter": "uncaught", "label": "Uncaught Exceptions", "default": false },
                    ],
                });
                respond(&out, &mut seq, &message, capabilities, true);
                send_event(&out, &mut seq, "initialized", json!({}));
            }
            "setBreakpoints" => {
                let breakpoints: Vec<Value> = message["arguments"]["breakpoints"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(index, breakpoint)| json!({ "id": index + 1, "verified": true, "line": breakpoint["line"] }))
                    .collect();
                respond(&out, &mut seq, &message, json!({ "breakpoints": breakpoints }), true);
            }
            "configurationDone" => {
                respond(&out, &mut seq, &message, Value::Null, true);
                send_event(&out, &mut seq, "output", json!({ "category": "stdout", "output": settings.ready_output }));
                send_event(&out, &mut seq, "stopped", json!({ "reason": "breakpoint", "threadId": thread_id, "allThreadsStopped": true }));
            }
            "threads" => {
                respond(&out, &mut seq, &message, json!({ "threads": [{ "id": thread_id, "name": "main" }] }), true);
            }
            "stackTrace" => {
                let frames = json!({
                    "stackFrames": [{
                        "id": 100,
                        "name": "main",
                        "line": current_line,
                        "column": 1,
                        "source": { "name": "main.js", "path": source_file },
                    }],
                    "totalFrames": 1,
                });
                respond(&out, &mut seq, &message, frames, true);
            }
            "scopes" => {
                let scopes = json!({ "scopes": [{ "name": "Locals", "variablesReference": 42, "expensive": false, "namedVariables": 2 }] });
                respond(&out, &mut seq, &message, scopes, true);
            }
            "variables" => {
                let reference = message["arguments"]["variablesReference"].as_i64().unwrap_or_default();
                let variables = match reference {
                    42 => json!([
                        { "name": "x", "value": "42", "type": "number", "variablesReference": 0 },
                        { "name": "lazyObj", "value": "Object", "type": "Object", "variablesReference": 43, "presentationHint": { "lazy": true } },
                    ]),
                    43 => json!([{ "name": "lazyObj", "value": "{a: 1}", "type": "Object", "variablesReference": 0 }]),
                    _ => json!([]),
                };
                respond(&out, &mut seq, &message, json!({ "variables": variables }), true);
            }
            "evaluate" => {
                let expression = message["arguments"]["expression"].as_str().unwrap_or_default();
                let result = if expression == "x" { "42" } else { "43" };
                respond(&out, &mut seq, &message, json!({ "result": result, "type": "number", "variablesReference": 0 }), true);
            }
            "next" => {
                respond(&out, &mut seq, &message, Value::Null, true);
                current_line += 1;
                send_event(&out, &mut seq, "continued", json!({ "threadId": thread_id, "allThreadsContinued": false }));
                send_event(&out, &mut seq, "stopped", json!({ "reason": "step", "threadId": thread_id, "allThreadsStopped": true }));
            }
            "continue" => {
                respond(&out, &mut seq, &message, Value::Null, true);
                send_event(&out, &mut seq, "continued", json!({ "threadId": thread_id, "allThreadsContinued": false }));
            }
            "disconnect" => {
                respond(&out, &mut seq, &message, Value::Null, true);
                break;
            }
            _ => {
                respond(&out, &mut seq, &message, Value::Null, true);
            }
        }
    }
}

#[test]
fn fake_adapter_covers_start_breakpoint_step_variables_and_stop() {
    let root = temp_project("session");
    let source = root.join("main.js").to_string_lossy().to_string();
    let source_for_fake = source.clone();
    let launcher: AdapterLauncher = Box::new(move |launch, _cwd| {
        assert_eq!(launch.command.program, "node");
        assert!(launch.command.args.iter().any(|arg| arg.ends_with("dapDebugServer.js")), "adapter args: {:?}", launch.command.args);
        let port: u16 = launch.command.args[1].parse().expect("adapter port");
        assert_eq!(launch.tcp_port, Some(port));
        assert_eq!(launch.command.args[2], "127.0.0.1");
        let (to_adapter, from_service) = mpsc::channel();
        let (output_tx, output_rx) = mpsc::channel();
        let source_file = source_for_fake.clone();
        thread::spawn(move || fake_adapter(from_service, output_tx, source_file, FakeSettings::main()));
        Ok(AdapterStart {
            connection: Box::new(FakeConnection { sender: Some(to_adapter), log: None }) as Box<dyn AdapterConnection>,
            output: output_rx,
            child_connector: None,
        })
    });
    let service = DebugService::with_launcher(root.clone(), launcher);
    wait(service.set_adapter_main("js-debug", "/adapters/dapDebugServer.js")).expect("set adapter main");
    let mut seen = Vec::new();

    let mut breakpoint = Breakpoint::new(&source, 12);
    breakpoint.condition = Some("x == 41".into());
    let saved = wait(service.set_breakpoints(&source, vec![breakpoint])).expect("set breakpoints");
    assert_eq!(saved.len(), 1);
    assert!(root.join(".mirai").join("breakpoints.json").exists());
    wait_for(&service, &mut seen, "unverified snapshot", |event| matches!(event, DebugEvent::BreakpointsVerified(breakpoints) if breakpoints.len() == 1 && !breakpoints[0].verified));

    let config = json!({ "name": "Launch current file", "type": "node", "request": "launch", "program": source });
    wait(service.start(config)).expect("start session");

    let verified_event = wait_for(&service, &mut seen, "verified breakpoints", |event| matches!(event, DebugEvent::BreakpointsVerified(breakpoints) if breakpoints.iter().any(|breakpoint| breakpoint.verified)));
    match verified_event {
        DebugEvent::BreakpointsVerified(breakpoints) => {
            assert_eq!(breakpoints.len(), 1);
            assert_eq!(breakpoints[0].file, source);
            assert_eq!(breakpoints[0].line, 12);
            assert_eq!(breakpoints[0].id, saved[0].id);
        }
        _ => unreachable!(),
    }
    wait_for(&service, &mut seen, "output", |event| matches!(event, DebugEvent::Output { category, text } if category == "stdout" && text == "fake ready\n"));
    let stopped = wait_for(&service, &mut seen, "breakpoint stop", |event| matches!(event, DebugEvent::Stopped { reason, .. } if reason == "breakpoint"));
    match stopped {
        DebugEvent::Stopped { thread, reason, file, line } => {
            assert_eq!(thread, Some(7));
            assert_eq!(reason, "breakpoint");
            assert_eq!(file.as_deref(), Some(source.as_str()));
            assert_eq!(line, Some(12));
        }
        _ => unreachable!(),
    }

    let threads = wait(service.threads()).expect("threads");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, 7);
    assert_eq!(threads[0].name, "main");

    let frames = wait(service.stack_frames(7)).expect("stack frames");
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].id, 100);
    assert_eq!(frames[0].line, 12);
    assert_eq!(frames[0].path(), Some(source.as_str()));

    let scopes = wait(service.scopes(100)).expect("scopes");
    assert_eq!(scopes.len(), 1);
    assert_eq!(scopes[0].name, "Locals");
    assert_eq!(scopes[0].variables_reference, 42);

    let variables = wait(service.variables(42)).expect("variables");
    assert_eq!(variables.len(), 2);
    assert_eq!(variables[0].name, "x");
    assert_eq!(variables[0].value, "42");
    assert!(variables[1].is_lazy());
    assert_eq!(variables[1].variables_reference, 43);
    let lazy = wait(service.variables(43)).expect("lazy variable");
    assert_eq!(lazy.len(), 1);
    assert_eq!(lazy[0].value, "{a: 1}");

    let evaluated = wait(service.evaluate("x + 1", Some(100))).expect("evaluate");
    assert_eq!(evaluated.value, "43");
    assert_eq!(evaluated.type_name.as_deref(), Some("number"));

    let watch_id = wait(service.add_watch_expression("x")).expect("add watch");
    let watches = wait(service.watch_expressions()).expect("watch expressions");
    assert_eq!(watches.len(), 1);
    assert_eq!(watches[0].id, watch_id);
    assert_eq!(watches[0].name, "x");
    let results = wait(service.evaluate_watches(100)).expect("evaluate watches");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "x");
    assert_eq!(results[0].value.as_deref(), Some("42"));
    assert!(results[0].error.is_none());

    wait(service.step_over(7)).expect("step over");
    wait_for(&service, &mut seen, "continued after step", |event| matches!(event, DebugEvent::Continued { thread: Some(7) }));
    let stepped = wait_for(&service, &mut seen, "step stop", |event| matches!(event, DebugEvent::Stopped { reason, .. } if reason == "step"));
    match stepped {
        DebugEvent::Stopped { thread, reason, file, line } => {
            assert_eq!(thread, Some(7));
            assert_eq!(reason, "step");
            assert_eq!(file.as_deref(), Some(source.as_str()));
            assert_eq!(line, Some(13));
        }
        _ => unreachable!(),
    }

    let changed = vec![Breakpoint::new(&source, 12), Breakpoint::new(&source, 20)];
    let saved = wait(service.set_breakpoints(&source, changed)).expect("update breakpoints");
    assert_eq!(saved.len(), 2);
    let updated = wait_for(&service, &mut seen, "updated breakpoints verified", |event| matches!(event, DebugEvent::BreakpointsVerified(breakpoints) if breakpoints.len() == 2 && breakpoints.iter().all(|breakpoint| breakpoint.verified)));
    match updated {
        DebugEvent::BreakpointsVerified(breakpoints) => assert_eq!(breakpoints.iter().map(|breakpoint| breakpoint.line).collect::<Vec<_>>(), vec![12, 20]),
        _ => unreachable!(),
    }

    wait(service.continue_execution(7)).expect("continue");
    wait_for(&service, &mut seen, "continued", |event| matches!(event, DebugEvent::Continued { thread: Some(7) }));

    wait(service.stop()).expect("stop");
    wait_for(&service, &mut seen, "terminated", |event| matches!(event, DebugEvent::Terminated));
    assert!(wait(service.threads()).is_err(), "no live session after stop");

    drop(service);
    std::fs::remove_dir_all(root).ok();
}

fn fake_parent_adapter(from_service: mpsc::Receiver<Value>, out: mpsc::Sender<AdapterOutput>, source_file: String) {
    let mut seq = 1u64;
    while let Ok(message) = from_service.recv() {
        if message["type"] == "response" {
            continue;
        }
        let command = message["command"].as_str().unwrap_or_default().to_owned();
        match command.as_str() {
            "initialize" => {
                let capabilities = json!({ "supportsConfigurationDoneRequest": true });
                respond(&out, &mut seq, &message, capabilities, true);
            }
            "launch" => {
                respond(&out, &mut seq, &message, Value::Null, true);
                let request = json!({
                    "type": "request",
                    "seq": 900,
                    "command": "startDebugging",
                    "arguments": {
                        "request": "launch",
                        "configuration": {
                            "name": "Child",
                            "type": "node",
                            "program": source_file,
                        },
                    },
                });
                let _ = out.send(AdapterOutput::Message(request));
            }
            "disconnect" => {
                respond(&out, &mut seq, &message, Value::Null, true);
                break;
            }
            _ => respond(&out, &mut seq, &message, Value::Null, true),
        }
    }
}

#[test]
fn adapter_paths_are_kept_per_adapter_name() {
    let root = temp_project("adapters");
    let launcher: AdapterLauncher = Box::new(|_, _| Err("not launched".into()));
    let service = DebugService::with_launcher(root.clone(), launcher);
    let php = json!({ "name": "Listen for Xdebug", "type": "php", "request": "launch", "port": 9003 });
    let node = json!({ "name": "Launch current file", "type": "node", "request": "launch", "program": "a.js" });
    assert!(wait(service.resolve_adapter(node.clone())).is_err());
    wait(service.set_adapter_main("php-debug", "/adapters/phpDebug.js")).expect("php adapter");
    wait(service.set_adapter_main("js-debug", "/adapters/dapDebugServer.js")).expect("js adapter");
    let php_command = wait(service.resolve_adapter(php)).expect("php command");
    assert_eq!(php_command.program, "node");
    assert_eq!(php_command.args, vec!["/adapters/phpDebug.js"]);
    let node_command = wait(service.resolve_adapter(node)).expect("node command");
    assert_eq!(node_command.program, "node");
    assert_eq!(node_command.args[0], "/adapters/dapDebugServer.js");
    assert_eq!(node_command.args[2], "127.0.0.1");
    let port: u16 = node_command.args[1].parse().expect("adapter port");
    assert!(port > 0);
    drop(service);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn reverse_start_debugging_opens_a_child_session() {
    let root = temp_project("child");
    let source = root.join("child.js").to_string_lossy().to_string();
    let parent_log = Arc::new(Mutex::new(Vec::new()));
    let child_log = Arc::new(Mutex::new(Vec::new()));
    let shared_parent_log = parent_log.clone();
    let shared_child_log = child_log.clone();
    let launcher_source = source.clone();
    let launcher: AdapterLauncher = Box::new(move |launch, _cwd| {
        assert_eq!(launch.command.program, "node");
        assert_eq!(launch.command.args[0], "/adapters/dapDebugServer.js");
        let port: u16 = launch.command.args[1].parse().expect("adapter port");
        assert_eq!(launch.tcp_port, Some(port));
        assert_eq!(launch.command.args[2], "127.0.0.1");

        let (to_parent, from_parent) = mpsc::channel();
        let (parent_out, parent_rx) = mpsc::channel();
        let source_for_parent = launcher_source.clone();
        thread::spawn(move || fake_parent_adapter(from_parent, parent_out, source_for_parent));

        let source_for_child = launcher_source.clone();
        let child_log_for_connector = shared_child_log.clone();
        let connector: ChildConnector = Box::new(move || {
            let (to_child, from_child) = mpsc::channel();
            let (child_out, child_rx) = mpsc::channel();
            let source = source_for_child.clone();
            thread::spawn(move || fake_adapter(from_child, child_out, source, FakeSettings::child()));
            let connection = FakeConnection { sender: Some(to_child), log: Some(child_log_for_connector.clone()) };
            Ok((Box::new(connection) as Box<dyn AdapterConnection>, child_rx))
        });
        let connection = FakeConnection { sender: Some(to_parent), log: Some(shared_parent_log.clone()) };
        Ok(AdapterStart { connection: Box::new(connection), output: parent_rx, child_connector: Some(connector) })
    });
    let service = DebugService::with_launcher(root.clone(), launcher);
    wait(service.set_adapter_main("js-debug", "/adapters/dapDebugServer.js")).expect("set adapter main");
    let mut seen = Vec::new();

    let config = json!({ "name": "Launch current file", "type": "node", "request": "launch", "program": source });
    wait(service.start(config)).expect("start session");
    wait_for(&service, &mut seen, "child output", |event| matches!(event, DebugEvent::Output { category, text } if category == "stdout" && text == "child ready\n"));
    let stopped = wait_for(&service, &mut seen, "child stop", |event| matches!(event, DebugEvent::Stopped { reason, .. } if reason == "breakpoint"));
    match stopped {
        DebugEvent::Stopped { thread, reason, file, line } => {
            assert_eq!(thread, Some(8));
            assert_eq!(reason, "breakpoint");
            assert_eq!(file.as_deref(), Some(source.as_str()));
            assert_eq!(line, Some(12));
        }
        _ => unreachable!(),
    }

    {
        let messages = parent_log.lock().unwrap();
        let response = messages
            .iter()
            .find(|message| message["type"] == "response" && message["command"] == "startDebugging")
            .expect("parent got a startDebugging response");
        assert_eq!(response["request_seq"], 900);
        assert_eq!(response["success"], true);
    }
    {
        let messages = child_log.lock().unwrap();
        let launch = messages.iter().find(|message| message["command"] == "launch").expect("child got launch");
        assert_eq!(launch["arguments"]["program"], source);
        assert_eq!(launch["arguments"]["name"], "Child");
    }

    let threads = wait(service.threads()).expect("child threads");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, 8);
    let frames = wait(service.stack_frames(8)).expect("child frames");
    assert_eq!(frames[0].line, 12);
    let scopes = wait(service.scopes(frames[0].id)).expect("child scopes");
    assert_eq!(scopes[0].variables_reference, 42);
    let variables = wait(service.variables(42)).expect("child variables");
    assert_eq!(variables[0].value, "42");

    wait(service.step_over(8)).expect("step child");
    wait_for(&service, &mut seen, "child continued", |event| matches!(event, DebugEvent::Continued { thread: Some(8) }));
    let stepped = wait_for(&service, &mut seen, "child step stop", |event| matches!(event, DebugEvent::Stopped { reason, .. } if reason == "step"));
    match stepped {
        DebugEvent::Stopped { thread, file, line, .. } => {
            assert_eq!(thread, Some(8));
            assert_eq!(file.as_deref(), Some(source.as_str()));
            assert_eq!(line, Some(13));
        }
        _ => unreachable!(),
    }

    wait(service.stop()).expect("stop");
    wait_for(&service, &mut seen, "terminated", |event| matches!(event, DebugEvent::Terminated));
    drop(service);
    std::fs::remove_dir_all(root).ok();
}
