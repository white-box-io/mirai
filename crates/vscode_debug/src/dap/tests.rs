use std::sync::mpsc;

use serde_json::{Value, json};

use super::*;
use crate::model::{BreakpointData, DebugModel};
use crate::session::Session;

fn session(configuration: Value) -> Session {
    Session::new("s1".into(), 1, configuration.clone(), configuration, None, json!({}))
}

fn response(request: &Value, body: Value) -> Value {
    json!({ "type": "response", "seq": 100, "request_seq": request["seq"], "command": request["command"], "success": true, "body": body })
}

fn event(name: &str, body: Value) -> Value {
    json!({ "type": "event", "seq": 200, "event": name, "body": body })
}

fn commands(messages: &[Value]) -> Vec<&str> {
    messages.iter().map(|message| message["command"].as_str().unwrap_or_default()).collect()
}

#[test]
fn framing_round_trips_and_waits_for_a_whole_body() {
    let message = json!({ "type": "event", "event": "output", "body": { "output": "héllo\n" } });
    let bytes = encode(&message);
    let mut decoder = Decoder::default();
    decoder.push(&bytes[..10]);
    assert!(decoder.next_message().is_none());
    decoder.push(&bytes[10..bytes.len() - 3]);
    assert!(decoder.next_message().is_none());
    decoder.push(&bytes[bytes.len() - 3..]);
    decoder.push(&encode(&json!({ "seq": 2 })));
    assert_eq!(decoder.next_message().unwrap().unwrap(), message);
    assert_eq!(decoder.next_message().unwrap().unwrap(), json!({ "seq": 2 }));
    assert!(decoder.next_message().is_none());
}

#[test]
fn a_header_without_a_length_is_reported_and_skipped() {
    let mut decoder = Decoder::default();
    decoder.push(b"X-Other: 1\r\n\r\n");
    decoder.push(&encode(&json!({ "ok": true })));
    assert!(decoder.next_message().unwrap().is_err());
    assert_eq!(decoder.next_message().unwrap().unwrap(), json!({ "ok": true }));
}

#[test]
fn the_reader_sends_messages_then_closed() {
    let mut bytes = encode(&json!({ "a": 1 }));
    bytes.extend(encode(&json!({ "b": 2 })));
    let (sender, receiver) = mpsc::channel();
    read_messages(&bytes[..], &sender);
    let got: Vec<_> = receiver.try_iter().collect();
    assert!(matches!(&got[0], AdapterOutput::Message(message) if message["a"] == 1));
    assert!(matches!(&got[1], AdapterOutput::Message(message) if message["b"] == 2));
    assert!(matches!(got[2], AdapterOutput::Closed));
}

#[test]
fn adapters_by_type() {
    assert_eq!(adapter_for(&json!({ "type": "lldb" })).unwrap().program, "lldb-dap");
    assert_eq!(adapter_for(&json!({ "type": "gdb" })).unwrap().args, ["-i", "dap"]);
    assert_eq!(adapter_for(&json!({ "type": "debugpy" })).unwrap().args, ["-m", "debugpy.adapter"]);
    let custom = adapter_for(&json!({ "type": "lldb", "debugAdapterPath": "C:/llvm/lldb-dap.exe" })).unwrap();
    assert_eq!(custom.program, "C:/llvm/lldb-dap.exe");
    assert!(adapter_for(&json!({ "type": "my-own", "debugAdapterPath": "/bin/adapter", "debugAdapterArgs": ["--stdio"] })).unwrap().args == ["--stdio"]);
    let error = adapter_for(&json!({ "type": "pwa-node" })).unwrap_err();
    assert!(error.contains("pwa-node"));
    assert!(adapter_for(&json!({})).is_err());
}

#[test]
fn a_whole_session_from_initialize_to_exit() {
    let mut model = DebugModel::default();
    let uri = json!({ "scheme": "file", "path": "/work/src/main.rs" });
    model.add_breakpoints(&uri, vec![BreakpointData::at(5), BreakpointData { enabled: false, ..BreakpointData::at(9) }, BreakpointData::at(12)]);
    let mut driver = Driver::new(session(json!({ "type": "lldb", "request": "launch", "name": "Run", "program": "/work/target/debug/app" })));

    let start = driver.start();
    assert_eq!(commands(&start), ["initialize"]);
    assert_eq!(start[0]["arguments"]["clientID"], "mirai");
    assert_eq!(start[0]["arguments"]["adapterID"], "lldb");

    let capabilities = json!({
        "supportsConfigurationDoneRequest": true,
        "exceptionBreakpointFilters": [{ "filter": "rust_panic", "label": "Rust: on panic", "default": true }, { "filter": "cpp_throw", "label": "C++: on throw" }],
    });
    let (out, events) = driver.handle(&response(&start[0], capabilities), &mut model);
    assert_eq!(events, [DebugEvent::Initialized]);
    assert_eq!(commands(&out), ["launch"]);
    assert_eq!(out[0]["arguments"]["program"], "/work/target/debug/app");

    let (configure, _) = driver.handle(&event("initialized", json!({})), &mut model);
    assert_eq!(commands(&configure), ["setBreakpoints", "setExceptionBreakpoints"]);
    assert_eq!(configure[0]["arguments"]["source"]["path"], if cfg!(windows) { "\\work\\src\\main.rs" } else { "/work/src/main.rs" });
    assert_eq!(configure[0]["arguments"]["breakpoints"], json!([{ "line": 5 }, { "line": 12 }]));
    assert_eq!(configure[1]["arguments"]["filters"], json!(["rust_panic"]));

    let (out, events) = driver.handle(&response(&configure[0], json!({ "breakpoints": [{ "id": 1, "verified": true, "line": 5 }, { "id": 2, "verified": true, "line": 13 }] })), &mut model);
    assert!(out.is_empty(), "configurationDone waits for every answer");
    assert_eq!(events, [DebugEvent::BreakpointsChanged]);
    let moved: Vec<u32> = model.breakpoints_in(&model.breakpoints[0].uri_string()).map(|breakpoint| breakpoint.line_number()).collect();
    assert!(moved.contains(&13), "the adapter's line wins: {moved:?}");

    let (done, _) = driver.handle(&response(&configure[1], Value::Null), &mut model);
    assert_eq!(commands(&done), ["configurationDone"]);
    let (_, events) = driver.handle(&response(&done[0], Value::Null), &mut model);
    assert_eq!(events, [DebugEvent::Started]);
    assert!(driver.session.configuration_done);

    let (out, events) = driver.handle(&event("stopped", json!({ "reason": "breakpoint", "threadId": 7, "allThreadsStopped": true })), &mut model);
    assert_eq!(events, [DebugEvent::Stopped { thread_id: Some(7), reason: "breakpoint".into() }]);
    assert_eq!(commands(&out), ["threads", "stackTrace"]);
    driver.handle(&response(&out[0], json!({ "threads": [{ "id": 7, "name": "main" }] })), &mut model);
    let frames = json!({ "stackFrames": [{ "id": 1000, "name": "app::main", "line": 13, "column": 5, "source": { "path": "/work/src/main.rs" } }], "totalFrames": 1 });
    let (_, events) = driver.handle(&response(&out[1], frames), &mut model);
    assert_eq!(events, [DebugEvent::StackTrace { thread_id: 7 }]);
    let thread = driver.session.thread(7).unwrap();
    assert_eq!(thread.frames[0].name, "app::main");
    assert_eq!(thread.frames[0].path(), Some("/work/src/main.rs"));
    assert_eq!(thread.total_frames, None);

    let step = driver.step("next", 7);
    assert_eq!(step[0]["arguments"]["threadId"], 7);
    assert!(!driver.session.thread(7).unwrap().stopped);

    let (_, events) = driver.handle(&event("output", json!({ "category": "stdout", "output": "hello\n" })), &mut model);
    assert_eq!(events, [DebugEvent::Output]);
    assert_eq!(driver.repl.len(), 1);

    let (_, events) = driver.handle(&event("exited", json!({ "exitCode": 3 })), &mut model);
    assert_eq!(events, [DebugEvent::Exited { code: 3 }]);
    let (out, events) = driver.handle(&event("terminated", json!({})), &mut model);
    assert_eq!(events, [DebugEvent::Terminated]);
    assert_eq!(commands(&out), ["disconnect"]);
    assert_eq!(out[0]["arguments"]["terminateDebuggee"], true);
    assert!(driver.adapter_exited().is_empty(), "already reported as terminated");
}

#[test]
fn initialized_before_the_launch_is_configured_after_it() {
    let mut model = DebugModel::default();
    let mut driver = Driver::new(session(json!({ "type": "gdb", "request": "attach", "name": "Attach" })));
    let start = driver.start();
    let (out, _) = driver.handle(&event("initialized", json!({})), &mut model);
    assert!(out.is_empty());
    let (out, _) = driver.handle(&response(&start[0], json!({})), &mut model);
    assert_eq!(commands(&out), ["attach"], "no breakpoints, no filters and no configurationDone support");
    assert!(driver.session.configuration_done);
}

#[test]
fn a_failed_launch_reports_and_disconnects() {
    let mut model = DebugModel::default();
    let mut driver = Driver::new(session(json!({ "type": "lldb", "request": "launch", "name": "Run" })));
    let start = driver.start();
    let (out, _) = driver.handle(&response(&start[0], json!({})), &mut model);
    let failed = json!({ "type": "response", "seq": 9, "request_seq": out[0]["seq"], "command": "launch", "success": false, "message": "program not found" });
    let (out, events) = driver.handle(&failed, &mut model);
    assert_eq!(events, [DebugEvent::Error("program not found".into())]);
    assert_eq!(commands(&out), ["disconnect"]);
}

#[test]
fn reverse_requests_are_refused_politely() {
    let mut model = DebugModel::default();
    let mut driver = Driver::new(session(json!({ "type": "lldb", "name": "Run" })));
    let request = json!({ "type": "request", "seq": 4, "command": "runInTerminal", "arguments": {} });
    let (out, _) = driver.handle(&request, &mut model);
    assert_eq!(out[0]["type"], "response");
    assert_eq!(out[0]["request_seq"], 4);
    assert_eq!(out[0]["success"], false);
    assert!(out[0]["seq"].is_i64());
}

#[test]
fn an_adapter_that_dies_ends_the_session_once() {
    let mut driver = Driver::new(session(json!({ "type": "lldb", "name": "Run" })));
    driver.start();
    assert_eq!(driver.adapter_exited(), [DebugEvent::Terminated]);
    assert!(driver.adapter_exited().is_empty());
    assert!(driver.stop().is_empty(), "nothing to disconnect from");
}
