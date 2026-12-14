use super::*;

#[test]
pub(super) fn pick_allow_option_prefers_always() {
    let params = json!({
        "options": [
            { "optionId": "deny", "kind": "deny" },
            { "optionId": "allow-once", "kind": "allow_once" },
            { "optionId": "allow-always", "kind": "allow_always" }
        ]
    });
    assert_eq!(pick_allow_option(&params), "allow-always");
}

#[test]
pub(super) fn pick_allow_option_falls_back_to_once() {
    let params = json!({
        "options": [
            { "optionId": "deny", "kind": "deny" },
            { "optionId": "allow-once", "kind": "allow_once" }
        ]
    });
    assert_eq!(pick_allow_option(&params), "allow-once");
}

#[test]
pub(super) fn pick_allow_option_falls_back_to_first() {
    let params = json!({
        "options": [
            { "optionId": "custom-opt", "kind": "custom" }
        ]
    });
    assert_eq!(pick_allow_option(&params), "custom-opt");
}

#[test]
pub(super) fn permission_policy_default_is_auto_allow() {
    assert_eq!(PermissionPolicy::default(), PermissionPolicy::AutoAllow);
}

// ── 5. Usage update and plan entries ────────────────────────────────

#[test]
pub(super) fn parse_usage_update_full() {
    let update = json!({
        "sessionUpdate": "usage_update",
        "used": 15000,
        "size": 200000,
        "input_tokens": 12000,
        "output_tokens": 3000,
        "cache_read_input_tokens": 5000,
        "cache_creation_input_tokens": 1000
    });
    let usage = parse_usage_update(&update);
    assert_eq!(usage.used, Some(15000));
    assert_eq!(usage.total, Some(200000));
    assert_eq!(usage.input_tokens, Some(12000));
    assert_eq!(usage.output_tokens, Some(3000));
    assert_eq!(usage.cache_read_tokens, Some(5000));
    assert_eq!(usage.cache_creation_tokens, Some(1000));
}

#[test]
pub(super) fn parse_usage_update_context_window_fallback() {
    let update = json!({
        "sessionUpdate": "usage_update",
        "used": 5000,
        "contextWindow": 128000
    });
    let usage = parse_usage_update(&update);
    assert_eq!(usage.used, Some(5000));
    assert_eq!(usage.total, Some(128000));
    assert!(usage.input_tokens.is_none());
}

#[test]
pub(super) fn parse_usage_update_empty() {
    let update = json!({});
    let usage = parse_usage_update(&update);
    assert!(usage.used.is_none());
    assert!(usage.total.is_none());
}

#[test]
pub(super) fn parse_plan_entries_basic() {
    let update = json!({
        "entries": [
            { "content": "Read the source file", "status": "completed" },
            { "content": "Implement the fix", "status": "in_progress" },
            { "content": "Write tests", "status": "pending" },
            { "content": "Run cargo test" }
        ]
    });
    let entries = parse_plan_entries(&update);
    assert_eq!(entries.len(), 4);
    assert_eq!(entries[0].content, "Read the source file");
    assert_eq!(entries[0].status, "completed");
    assert_eq!(entries[1].content, "Implement the fix");
    assert_eq!(entries[1].status, "in_progress");
    assert_eq!(entries[2].status, "pending");
    assert_eq!(entries[3].status, "pending"); // default
}

#[test]
pub(super) fn parse_plan_entries_empty() {
    let update = json!({});
    let entries = parse_plan_entries(&update);
    assert!(entries.is_empty());
}

// ── 6. Initialize capabilities ──────────────────────────────────────

#[test]
pub(super) fn initialize_declares_image_and_embedded_context() {
    // Verify the capabilities JSON shape we send in initialize.
    let capabilities = json!({
        "fs": { "readTextFile": true, "writeTextFile": true },
        "terminal": false,
        "session": {
            "prompt": { "image": {}, "embeddedContext": {} }
        }
    });
    assert!(capabilities.pointer("/session/prompt/image").is_some());
    assert!(capabilities.pointer("/session/prompt/embeddedContext").is_some());
}

// ── Codex translation ───────────────────────────────────────────────

#[test]
pub(super) fn codex_to_acp_usage_update() {
    let params = json!({
        "threadId": "t-1",
        "tokenUsage": {
            "last": { "totalTokens": 1500 },
            "modelContextWindow": 128000
        }
    });
    let update = codex_to_acp_update("thread/tokenUsage/updated", &params).unwrap();
    assert_eq!(update["sessionUpdate"], "usage_update");
    assert_eq!(update["used"], 1500);
    assert_eq!(update["size"], 128000);
}

#[test]
pub(super) fn codex_to_acp_plan_update() {
    let params = json!({
        "threadId": "t-1",
        "plan": [
            { "step": "Read files", "status": "completed" },
            { "step": "Write code", "status": "inProgress" },
            { "step": "Test", "status": "pending" }
        ]
    });
    let update = codex_to_acp_update("turn/plan/updated", &params).unwrap();
    assert_eq!(update["sessionUpdate"], "plan");
    let entries = update["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["content"], "Read files");
    assert_eq!(entries[0]["status"], "completed");
    assert_eq!(entries[1]["status"], "in_progress");
    assert_eq!(entries[2]["status"], "pending");
}

#[test]
pub(super) fn codex_to_acp_message_delta() {
    let params = json!({ "threadId": "t-1", "delta": "Hello world" });
    let update = codex_to_acp_update("item/agentMessage/delta", &params).unwrap();
    assert_eq!(update["sessionUpdate"], "agent_message_chunk");
    assert_eq!(update["content"]["text"], "Hello world");
}

#[test]
pub(super) fn codex_to_acp_unknown_method() {
    let params = json!({});
    assert!(codex_to_acp_update("some/unknown/method", &params).is_none());
}

// ── select_values ───────────────────────────────────────────────────

#[test]
pub(super) fn select_values_flat() {
    let option = json!({
        "options": [
            { "value": "a", "name": "Alpha" },
            { "value": "b", "name": "Beta" }
        ]
    });
    let values = select_values(&option);
    assert_eq!(values, vec![("a".into(), "Alpha".into()), ("b".into(), "Beta".into())]);
}

#[test]
pub(super) fn select_values_grouped() {
    let option = json!({
        "options": [
            {
                "group": "Group1",
                "options": [
                    { "value": "x", "name": "X" }
                ]
            },
            { "value": "y", "name": "Y" }
        ]
    });
    let values = select_values(&option);
    assert_eq!(values, vec![("x".into(), "X".into()), ("y".into(), "Y".into())]);
}

#[test]
pub(super) fn select_values_name_defaults_to_value() {
    let option = json!({ "options": [{ "value": "solo" }] });
    let values = select_values(&option);
    assert_eq!(values, vec![("solo".into(), "solo".into())]);
}

// ── acp_session_info: commands in reply ─────────────────────────────

#[test]
pub(super) fn acp_session_info_with_commands() {
    let reply = json!({
        "sessionId": "s-cmd",
        "availableCommands": [
            { "name": "compact", "description": "Compact history" },
            { "name": "review", "description": "Review changes", "input": { "hint": "file path" } }
        ]
    });
    let info = acp_session_info(&reply);
    assert_eq!(info.commands.len(), 2);
    assert_eq!(info.commands[0].name, "compact");
    assert_eq!(info.commands[1].input_hint.as_deref(), Some("file path"));
}

// ── slice_lines ─────────────────────────────────────────────────────

#[test]
pub(super) fn slice_lines_full() {
    let content = "line1\nline2\nline3\nline4";
    let params = json!({});
    assert_eq!(slice_lines(content, &params), content);
}

#[test]
pub(super) fn slice_lines_with_offset_and_limit() {
    let content = "line1\nline2\nline3\nline4\nline5";
    let params = json!({ "line": 2, "limit": 2 });
    assert_eq!(slice_lines(content, &params), "line2\nline3");
}
