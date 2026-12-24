use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::task::LocalSet;

use super::{ServerDeps, serve};
use crate::keys::ProviderChoice;
use crate::provider::{CancelSignal, ChatMessage, ProviderConfig, ProviderError, StreamEvent, ToolCall, ToolSpec};
use crate::turn::ChatBackend;

type Script = Rc<std::cell::RefCell<VecDeque<Vec<StreamEvent>>>>;

struct ScriptedBackend {
    script: Script,
    wait_for_cancel: bool,
}

impl ChatBackend for ScriptedBackend {
    async fn chat(
        &mut self,
        _config: &ProviderConfig,
        _messages: &[ChatMessage],
        _tools: &[ToolSpec],
        _max_tokens: u32,
        mut cancel: CancelSignal,
        on_event: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        if self.wait_for_cancel {
            while !*cancel.borrow() {
                let _ = cancel.changed().await;
            }
            return Err(ProviderError::Cancelled);
        }
        let events = self.script.borrow_mut().pop_front().unwrap_or_default();
        events.into_iter().for_each(|event| on_event(event));
        Ok(())
    }
}

fn choice() -> ProviderChoice {
    let config = ProviderConfig { base_url: String::new(), api_key: "k".into(), model: "m".into(), extra_headers: vec![] };
    ProviderChoice { label: "Test".into(), configs: vec![config], models: vec!["m".into()], model: "m".into(), context_window: 1000, provider_id: "test".into(), request_limit: None }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mirai-agent-acp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Client {
    to_server: DuplexStream,
    from_server: tokio::io::Lines<BufReader<DuplexStream>>,
}

impl Client {
    async fn send(&mut self, message: Value) {
        self.to_server.write_all(format!("{message}\n").as_bytes()).await.unwrap();
    }

    async fn read(&mut self) -> Value {
        let line = self.from_server.next_line().await.unwrap().expect("server closed");
        serde_json::from_str(&line).unwrap()
    }

    async fn read_until_reply(&mut self, id: u64) -> (Vec<Value>, Value) {
        let mut updates = Vec::new();
        loop {
            let message = self.read().await;
            if message["id"] == json!(id) {
                return (updates, message);
            }
            updates.push(message["params"]["update"].clone());
        }
    }
}

fn start(script: Vec<Vec<StreamEvent>>, wait_for_cancel: bool, store_dir: PathBuf) -> Client {
    let (to_server, server_input) = tokio::io::duplex(64 * 1024);
    let (server_output, from_server) = tokio::io::duplex(64 * 1024);
    let script: Script = Rc::new(std::cell::RefCell::new(script.into()));
    let deps = ServerDeps {
        new_backend: Rc::new(move |_choice: &ProviderChoice| ScriptedBackend { script: script.clone(), wait_for_cancel }),
        choose_provider: Rc::new(|_, _| Ok(choice())),
        store_dir,
        rules: None,
    };
    tokio::task::spawn_local(serve(BufReader::new(server_input), server_output, deps));
    Client { to_server, from_server: BufReader::new(from_server).lines() }
}

fn text_then_done(text: &str) -> Vec<StreamEvent> {
    vec![StreamEvent::TextDelta(text.into()), StreamEvent::Finished { reason: "stop".into() }]
}

fn read_call(path: &str) -> Vec<StreamEvent> {
    let call = ToolCall { id: "call1".into(), name: "read".into(), arguments: json!({ "path": path }).to_string() };
    vec![StreamEvent::ToolCallDone(call), StreamEvent::Finished { reason: "tool_calls".into() }]
}

async fn open_session(client: &mut Client, cwd: &str) -> String {
    client.send(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": 1 } })).await;
    let initialized = client.read().await;
    assert_eq!(initialized["result"]["agentCapabilities"]["loadSession"], true);
    client.send(json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new", "params": { "cwd": cwd, "mcpServers": [] } })).await;
    let created = client.read().await;
    assert_eq!(created["result"]["models"]["currentModelId"], "m");
    created["result"]["sessionId"].as_str().unwrap().to_string()
}

fn prompt_request(id: u64, session_id: &str, text: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "session/prompt", "params": { "sessionId": session_id, "prompt": [{ "type": "text", "text": text }] } })
}

#[::core::prelude::v1::test]
fn prompt_round_trip_streams_chunk_tool_call_and_end_turn() {
    let dir = temp_dir("round");
    std::fs::write(dir.join("a.txt"), "hello file").unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    LocalSet::new().block_on(&runtime, async {
        let script = vec![read_call("a.txt"), text_then_done("all done")];
        let mut client = start(script, false, dir.join("store"));
        let session_id = open_session(&mut client, &dir.display().to_string()).await;
        client.send(prompt_request(3, &session_id, "read it")).await;
        let (updates, reply) = client.read_until_reply(3).await;
        assert_eq!(reply["result"]["stopReason"], "end_turn");
        let kinds: Vec<&str> = updates.iter().map(|update| update["sessionUpdate"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["tool_call", "tool_call_update", "agent_message_chunk"]);
        assert_eq!(updates[0]["kind"], "read");
        assert_eq!(updates[1]["status"], "completed");
        assert_eq!(updates[2]["content"]["text"], "all done");
    });
    let _ = std::fs::remove_dir_all(dir);
}

#[::core::prelude::v1::test]
fn cancel_ends_a_running_prompt_and_second_prompt_is_rejected() {
    let dir = temp_dir("cancel");
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    LocalSet::new().block_on(&runtime, async {
        let mut client = start(vec![], true, dir.join("store"));
        let session_id = open_session(&mut client, &dir.display().to_string()).await;
        client.send(prompt_request(3, &session_id, "wait")).await;
        client.send(prompt_request(4, &session_id, "again")).await;
        let (_, rejected) = client.read_until_reply(4).await;
        assert!(rejected["error"]["message"].as_str().unwrap().contains("already running"));
        client.send(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session_id } })).await;
        let (_, reply) = client.read_until_reply(3).await;
        assert_eq!(reply["result"]["stopReason"], "cancelled");
    });
    let _ = std::fs::remove_dir_all(dir);
}

fn write_call(path: &str) -> Vec<StreamEvent> {
    let call = ToolCall { id: "call1".into(), name: "write".into(), arguments: json!({ "path": path, "content": "new" }).to_string() };
    vec![StreamEvent::ToolCallDone(call), StreamEvent::Finished { reason: "tool_calls".into() }]
}

/// Mirai's side of a permission request: answers it with `option_id` and returns the request.
async fn answer_permission(client: &mut Client, option_id: &str) -> Value {
    loop {
        let message = client.read().await;
        if message["method"] == "session/request_permission" {
            let reply = json!({ "jsonrpc": "2.0", "id": message["id"], "result": { "outcome": { "outcome": "selected", "optionId": option_id } } });
            client.send(reply).await;
            return message;
        }
    }
}

fn write_with_answer(name: &str, option_id: &str) -> (bool, Value, Value) {
    let dir = temp_dir(name);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let outcome = LocalSet::new().block_on(&runtime, async {
        let mut client = start(vec![write_call("b.txt"), text_then_done("done")], false, dir.join("store"));
        let session_id = open_session(&mut client, &dir.display().to_string()).await;
        client.send(prompt_request(3, &session_id, "write it")).await;
        let request = answer_permission(&mut client, option_id).await;
        let (updates, reply) = client.read_until_reply(3).await;
        assert_eq!(reply["result"]["stopReason"], "end_turn");
        let finished = updates.into_iter().find(|update| update["sessionUpdate"] == "tool_call_update").unwrap();
        (dir.join("b.txt").exists(), request, finished)
    });
    let _ = std::fs::remove_dir_all(dir);
    outcome
}

#[::core::prelude::v1::test]
fn a_write_asks_mirai_and_a_refusal_changes_nothing() {
    let (written, request, finished) = write_with_answer("refused", "reject_once");
    assert!(!written);
    assert_eq!(request["params"]["toolCall"]["kind"], "edit");
    assert_eq!(request["params"]["toolCall"]["toolCallId"], "call1");
    assert_eq!(finished["status"], "failed");
    assert!(finished["content"][0]["content"]["text"].as_str().unwrap().contains("refused"));
}

#[::core::prelude::v1::test]
fn an_allowed_write_runs() {
    let (written, _, finished) = write_with_answer("allowed", "allow_once");
    assert!(written);
    assert_eq!(finished["status"], "completed");
}

#[::core::prelude::v1::test]
fn loaded_session_replays_history_and_continues() {
    let dir = temp_dir("load");
    let store_dir = dir.join("store");
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    LocalSet::new().block_on(&runtime, async {
        let mut first = start(vec![text_then_done("first answer")], false, store_dir.clone());
        let session_id = open_session(&mut first, &dir.display().to_string()).await;
        first.send(prompt_request(3, &session_id, "question one")).await;
        first.read_until_reply(3).await;

        let mut second = start(vec![text_then_done("second answer")], false, store_dir.clone());
        second.send(json!({ "jsonrpc": "2.0", "id": 5, "method": "session/load", "params": { "sessionId": session_id, "cwd": "." } })).await;
        let (replayed, loaded) = second.read_until_reply(5).await;
        let kinds: Vec<&str> = replayed.iter().map(|update| update["sessionUpdate"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["user_message_chunk", "agent_message_chunk"]);
        assert_eq!(loaded["result"]["models"]["currentModelId"], "m");
        second.send(prompt_request(6, &session_id, "question two")).await;
        let (_, reply) = second.read_until_reply(6).await;
        assert_eq!(reply["result"]["stopReason"], "end_turn");
    });
    let _ = std::fs::remove_dir_all(dir);
}
