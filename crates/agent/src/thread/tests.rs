use super::{Thread, normalize_path, title_from_prompt};

#[test]
fn follow_ups_join_into_one_message_and_survive_saving() {
    let mut thread = Thread::new(0, "F:/p".into());
    assert_eq!(thread.take_follow_ups(), None);
    thread.follow_ups = vec!["first".into(), "second".into()];
    let restored = Thread::from_saved(thread.to_saved("a"), 0);
    assert_eq!(restored.follow_ups, ["first", "second"]);
    assert_eq!(thread.take_follow_ups().as_deref(), Some("first\n\nsecond"));
    assert!(thread.follow_ups.is_empty());
}

#[test]
fn title_skips_brain_tags_and_task_label() {
    assert_eq!(title_from_prompt("#brain:ui\nTask: create ONLY index.html"), "create ONLY index.html");
    assert_eq!(title_from_prompt("#brain:code #recipe:api fix login"), "fix login");
    assert_eq!(title_from_prompt("#brain:ui"), "New thread");
    assert_eq!(title_from_prompt("#brain:code
Do NOT use SSH or any server. Skip any VS Code profile check.
Add a footer to the stall page"), "Add a footer to the stall page");
}

#[test]
fn same_file_in_every_spelling_is_one_path() {
    let expected = r"F:\work\a.txt";
    for spelling in ["file:///f%3A/work/a.txt", "/F:/work/a.txt", "F:/work/a.txt", r"f:\work\a.txt"] {
        assert_eq!(normalize_path(spelling), expected, "{spelling}");
    }
}

#[test]
fn parent_thread_id_is_saved_and_old_files_load_without_it() {
    let mut thread = super::Thread::new(0, "C:\\work".into());
    thread.parent_thread_id = Some("parent-1".into());
    let mut saved_json = serde_json::to_value(thread.to_saved("codex")).unwrap();
    assert_eq!(super::Thread::from_saved(serde_json::from_value(saved_json.clone()).unwrap(), 0).parent_thread_id.as_deref(), Some("parent-1"));
    saved_json.as_object_mut().unwrap().remove("parent_thread_id");
    assert_eq!(super::Thread::from_saved(serde_json::from_value(saved_json).unwrap(), 0).parent_thread_id, None);
}

#[test]
fn task_threads_are_workers_even_without_a_parent() {
    let mut thread = super::Thread::new(0, "C:\\work".into());
    assert!(thread.started_by_you());
    thread.started_by_task = true;
    assert!(!thread.started_by_you());
    let saved_json = serde_json::to_value(thread.to_saved("kiro")).unwrap();
    assert!(super::Thread::from_saved(serde_json::from_value(saved_json).unwrap(), 0).started_by_task);
}

#[test]
fn old_leader_chat_file_loads_as_a_normal_parentless_thread() {
    let old_file = r#"{"id":"old-1","title":"Plan the release","agent_id":"claude-chat","model":null,"cwd":"C:\\work","items":[],
        "turns":3,"tool_calls":1,"files_touched":[],"leader_chat":true}"#;
    let saved: super::SavedThread = serde_json::from_str(old_file).expect("old thread file parses");
    let thread = super::Thread::from_saved(saved, 0);
    assert_eq!(thread.id, "old-1");
    assert_eq!(thread.title, "Plan the release");
    assert_eq!(thread.parent_thread_id, None);
    assert!(!thread.archived);
    let saved_again = serde_json::to_value(thread.to_saved("claude-chat")).unwrap();
    assert!(saved_again.get("leader_chat").is_none());
}

#[test]
fn apply_session_info_fills_session_fields() {
    let mut thread = super::Thread::new(0, "C:\\work".into());
    let info = crate::acp::SessionInfo {
        modes: vec![
            crate::acp::SessionMode { id: "default".into(), name: "Default".into(), description: String::new() },
            crate::acp::SessionMode { id: "plan".into(), name: "Plan".into(), description: String::new() },
        ],
        current_mode: Some("default".into()),
        mode_config_id: Some("mode-opt".into()),
        commands: vec![crate::acp::SlashCommand { name: "/help".into(), description: "help".into(), input_hint: None }],
        ..Default::default()
    };
    thread.apply_session_info(&info);
    assert_eq!(thread.modes.len(), 2);
    assert_eq!(thread.current_mode.as_deref(), Some("default"));
    assert_eq!(thread.mode_config_id.as_deref(), Some("mode-opt"));
    assert_eq!(thread.commands.len(), 1);
    assert_eq!(thread.commands[0].name, "/help");
}

#[test]
fn read_current_mode_update() {
    let mut thread = super::Thread::new(0, "C:\\work".into());
    let update = serde_json::json!({
        "sessionUpdate": "current_mode_update",
        "currentModeId": "plan"
    });
    thread.apply_update(&update);
    assert_eq!(thread.current_mode.as_deref(), Some("plan"));
}

#[test]
fn finish_turn_clears_pending_permission() {
    let mut thread = super::Thread::new(0, "C:\\work".into());
    thread.pending_permission = Some(crate::acp::PermissionRequest {
        request_id: 42,
        tool_call_id: None,
        tool_kind: None,
        title: "allow?".into(),
        description: None,
        options: Vec::new(),
    });
    thread.finish_turn(None);
    assert!(thread.pending_permission.is_none());
}
