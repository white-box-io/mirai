use super::History;
use crate::provider::{ChatMessage, ToolCall};

fn tool_round(history: &mut History, id: &str, result_bytes: usize) {
    history.push(ChatMessage::Assistant {
        content: None,
        tool_calls: vec![ToolCall { id: id.into(), name: "read".into(), arguments: "{}".into() }],
    });
    history.push(ChatMessage::Tool { tool_call_id: id.into(), content: "x".repeat(result_bytes) });
}

#[::core::prelude::v1::test]
fn nothing_changes_when_history_fits() {
    let mut history = History::new("system");
    history.push(ChatMessage::User { content: "hi".into() });
    let before = history.messages().to_vec();
    history.trim_to_fit(128_000);
    assert_eq!(history.messages(), before.as_slice());
}

#[::core::prelude::v1::test]
fn oldest_tool_results_are_shortened_first() {
    let mut history = History::new("system");
    history.push(ChatMessage::User { content: "task".into() });
    for number in 0..6 {
        tool_round(&mut history, &format!("c{number}"), 40_000);
    }
    history.trim_to_fit(60_000);
    let ChatMessage::Tool { content: oldest, .. } = &history.messages()[3] else { panic!("expected tool message") };
    assert_eq!(oldest, "[output trimmed: 40000 bytes]");
    let ChatMessage::Tool { content: newest, .. } = history.messages().last().unwrap() else {
        panic!("expected tool message")
    };
    assert_eq!(newest.len(), 40_000);
    assert!(matches!(history.messages()[0], ChatMessage::System { .. }));
}

#[::core::prelude::v1::test]
fn old_turns_are_dropped_but_last_user_stays() {
    let mut history = History::new("system");
    for number in 0..4 {
        history.push(ChatMessage::User { content: format!("question {number} {}", "y".repeat(20_000)) });
        history.push(ChatMessage::Assistant { content: Some("answer".into()), tool_calls: vec![] });
    }
    history.trim_to_fit(10_000);
    let users: Vec<&ChatMessage> =
        history.messages().iter().filter(|message| matches!(message, ChatMessage::User { .. })).collect();
    assert_eq!(users.len(), 1);
    let ChatMessage::User { content } = users[0] else { panic!("expected user") };
    assert!(content.starts_with("question 3"));
}
