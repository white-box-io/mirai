// Ported from rscode (https://github.com/rokartur/rscode, commit f8fa477fa15), Apache-2.0. Modified for Mirai.
//! The session's request bookkeeping.

use futures::channel::oneshot;
use serde_json::json;

use super::*;

#[test]
fn requests_count_up_and_responses_answer_them() {
    let mut session = Session::new("s".into(), 1, json!({ "type": "node", "name": "Launch" }), json!({}), None, json!({}));
    let (first, mut first_answer) = oneshot::channel();
    let (second, mut second_answer) = oneshot::channel();
    assert_eq!(session.request("threads", serde_json::Value::Null, first), json!({ "command": "threads", "type": "request", "seq": 1 }));
    assert_eq!(session.request("evaluate", json!({ "expression": "x" }), second)["seq"], 2);
    session.accept_response(&json!({ "type": "response", "request_seq": 1, "success": true, "command": "threads", "body": { "threads": [] } }));
    assert_eq!(first_answer.try_recv().unwrap(), Some(Ok(json!({ "threads": [] }))));
    session.accept_response(&json!({ "type": "response", "request_seq": 2, "success": false, "command": "evaluate", "message": "x", "body": { "error": { "format": "'{name}' is not defined", "variables": { "name": "x" } } } }));
    assert_eq!(second_answer.try_recv().unwrap().unwrap().unwrap_err()["message"], "'x' is not defined");
}

#[test]
fn stopped_and_continued_events_move_the_threads() {
    let mut session = Session::new("s".into(), 1, json!({ "type": "node", "name": "Launch" }), json!({}), None, json!({}));
    session.initialized = true;
    session.set_threads(&[json!({ "id": 1, "name": "main" }), json!({ "id": 2, "name": "worker" })]);
    assert_eq!(session.state(None), State::Running);
    session.stop_threads(&json!({ "reason": "breakpoint", "threadId": 1 }));
    assert_eq!(session.state(None), State::Stopped);
    assert_eq!(session.state(Some(2)), State::Running);
    assert_eq!(session.thread(1).unwrap().state_label(), "Paused on breakpoint");
    session.set_threads(&[json!({ "id": 1, "name": "main thread" })]);
    assert!(session.thread(1).unwrap().stopped, "a listed thread keeps its state");
    session.continue_threads(None);
    assert_eq!(session.state(None), State::Running);
}
