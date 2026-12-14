use std::collections::VecDeque;

use super::*;
use crate::provider::{CancelSignal, ChatMessage, ProviderConfig, ProviderError, StreamEvent, ToolCall, ToolSpec};
use crate::tools::test_support::TestDir;
use crate::tools::ToolRegistry;

type ScriptedStep = Result<Vec<StreamEvent>, ProviderError>;

struct ScriptedBackend {
    steps: VecDeque<ScriptedStep>,
    models_used: Vec<String>,
    messages_seen: Vec<usize>,
}

impl ScriptedBackend {
    fn new(steps: Vec<ScriptedStep>) -> Self {
        Self { steps: steps.into(), models_used: Vec::new(), messages_seen: Vec::new() }
    }
}

impl ChatBackend for ScriptedBackend {
    async fn chat(
        &mut self,
        config: &ProviderConfig,
        messages: &[ChatMessage],
        _tools: &[ToolSpec],
        _max_tokens: u32,
        _cancel: CancelSignal,
        on_event: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        self.models_used.push(config.model.clone());
        self.messages_seen.push(messages.len());
        let events = self.steps.pop_front().expect("script ran out of steps")?;
        events.into_iter().for_each(|event| on_event(event));
        Ok(())
    }
}

struct ListRotator {
    spare_models: Vec<String>,
}

impl KeyRotator for ListRotator {
    fn next(&mut self, _failed: &ProviderError) -> Option<ProviderConfig> {
        if self.spare_models.is_empty() {
            return None;
        }
        Some(config(&self.spare_models.remove(0)))
    }
}

fn config(model: &str) -> ProviderConfig {
    ProviderConfig { base_url: String::new(), api_key: String::new(), model: model.into(), extra_headers: vec![] }
}

fn tool_call_step(id: &str, name: &str, arguments: &str) -> ScriptedStep {
    let call = ToolCall { id: id.into(), name: name.into(), arguments: arguments.into() };
    Ok(vec![StreamEvent::ToolCallDone(call), StreamEvent::Finished { reason: "tool_calls".into() }])
}

fn text_step(text: &str) -> ScriptedStep {
    Ok(vec![
        StreamEvent::TextDelta(text.into()),
        StreamEvent::Usage { input: 10, output: 2, cached: 0 },
        StreamEvent::Finished { reason: "stop".into() },
    ])
}

async fn run_script(
    steps: Vec<ScriptedStep>,
    spare_models: Vec<&str>,
    settings: TurnSettings,
    dir: &TestDir,
) -> (ScriptedBackend, History, Vec<TurnUpdate>) {
    let mut backend = ScriptedBackend::new(steps);
    let mut rotator = ListRotator { spare_models: spare_models.into_iter().map(String::from).collect() };
    let mut history = History::new("system");
    history.push(ChatMessage::User { content: "do it".into() });
    let mut updates = Vec::new();
    run_turn(
        &mut backend,
        &mut rotator,
        &config("first"),
        &mut history,
        &ToolRegistry::new(),
        &dir.ctx,
        &settings,
        |update| updates.push(update),
    )
    .await;
    (backend, history, updates)
}

fn last_stop_reason(updates: &[TurnUpdate]) -> String {
    match updates.last() {
        Some(TurnUpdate::Done { stop_reason }) => stop_reason.clone(),
        other => panic!("turn did not end with Done: {other:?}"),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn tool_call_then_final_text() {
    let dir = TestDir::new();
    dir.write_file("note.txt", "secret words");
    let steps = vec![tool_call_step("call_1", "read", r#"{"path":"note.txt"}"#), text_step("All done")];
    let (backend, history, updates) = run_script(steps, vec![], TurnSettings::default(), &dir).await;

    assert_eq!(backend.messages_seen, [2, 4]);
    assert_eq!(last_stop_reason(&updates), "end_turn");
    assert!(updates.iter().any(|update| matches!(update, TurnUpdate::ToolStarted { name, .. } if name == "read")));
    assert!(updates.iter().any(
        |update| matches!(update, TurnUpdate::ToolFinished { output, is_error: false, .. } if output.contains("secret words"))
    ));
    assert!(updates.contains(&TurnUpdate::Text("All done".into())));
    assert!(updates.contains(&TurnUpdate::Usage { input: 10, output: 2, cached: 0 }));
    assert!(matches!(history.messages().last(), Some(ChatMessage::Assistant { content: Some(text), .. }) if text == "All done"));
}

#[tokio::test(flavor = "current_thread")]
async fn unknown_tool_and_bad_json_become_error_results() {
    let dir = TestDir::new();
    let steps = vec![
        tool_call_step("a", "fly", "{}"),
        tool_call_step("b", "read", "{not json"),
        text_step("ok"),
    ];
    let (_backend, history, updates) = run_script(steps, vec![], TurnSettings::default(), &dir).await;
    let error_results = updates
        .iter()
        .filter(|update| matches!(update, TurnUpdate::ToolFinished { is_error: true, .. }))
        .count();
    assert_eq!(error_results, 2);
    assert_eq!(last_stop_reason(&updates), "end_turn");
    assert_eq!(history.messages().len(), 7);
}

#[tokio::test(flavor = "current_thread")]
async fn rate_limit_rotates_to_next_config_and_retries_same_step() {
    let dir = TestDir::new();
    let steps = vec![Err(ProviderError::RateLimited { retry_after_secs: None }), Err(ProviderError::OutOfCredits), text_step("hello")];
    let (backend, _history, updates) =
        run_script(steps, vec!["second", "third"], TurnSettings::default(), &dir).await;
    assert_eq!(backend.models_used, ["first", "second", "third"]);
    assert_eq!(last_stop_reason(&updates), "end_turn");
}

#[tokio::test(flavor = "current_thread")]
async fn rate_limit_without_spare_key_reports_error() {
    let dir = TestDir::new();
    let (_backend, _history, updates) =
        run_script(vec![Err(ProviderError::RateLimited { retry_after_secs: None })], vec![], TurnSettings::default(), &dir).await;
    assert_eq!(updates, [TurnUpdate::Error("rate limited".into())]);
}

#[tokio::test(flavor = "current_thread")]
async fn rate_limit_with_retry_after_waits_then_retries() {
    let dir = TestDir::new();
    let steps = vec![Err(ProviderError::RateLimited { retry_after_secs: Some(0) }), text_step("hello")];
    let (backend, _history, updates) = run_script(steps, vec![], TurnSettings::default(), &dir).await;
    assert_eq!(backend.models_used, ["first", "first"]);
    assert_eq!(last_stop_reason(&updates), "end_turn");
}

#[tokio::test(flavor = "current_thread")]
async fn other_provider_errors_do_not_rotate() {
    let dir = TestDir::new();
    let steps = vec![Err(ProviderError::Network("down".into()))];
    let (backend, _history, updates) = run_script(steps, vec!["spare"], TurnSettings::default(), &dir).await;
    assert_eq!(backend.models_used, ["first"]);
    assert!(matches!(updates.last(), Some(TurnUpdate::Error(message)) if message.contains("down")));
}

#[tokio::test(flavor = "current_thread")]
async fn stops_at_max_steps() {
    let dir = TestDir::new();
    let steps = vec![
        tool_call_step("1", "glob", r#"{"pattern":"*"}"#),
        tool_call_step("2", "glob", r#"{"pattern":"*"}"#),
        tool_call_step("3", "glob", r#"{"pattern":"*"}"#),
    ];
    let settings = TurnSettings { max_steps: 2, context_window: 128_000 };
    let (backend, _history, updates) = run_script(steps, vec![], settings, &dir).await;
    assert_eq!(backend.models_used.len(), 2);
    assert_eq!(last_stop_reason(&updates), "max_steps");
}

#[tokio::test(flavor = "current_thread")]
async fn cancel_before_start_ends_turn_without_calling_model() {
    let dir = TestDir::new();
    dir.cancel_sender.send(true).unwrap();
    let (backend, _history, updates) = run_script(vec![], vec![], TurnSettings::default(), &dir).await;
    assert!(backend.models_used.is_empty());
    assert_eq!(last_stop_reason(&updates), "cancelled");
}
