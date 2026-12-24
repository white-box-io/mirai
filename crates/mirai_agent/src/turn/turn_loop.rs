use serde_json::{Value, json};

use crate::provider::limits::DEFAULT_MAX_TOKENS;
use crate::provider::{
    CancelSignal, ChatMessage, ProviderConfig, ProviderError, StreamEvent, ToolCall, ToolSpec, pick_max_tokens,
};
use crate::tools::{ToolContext, ToolOutput, ToolRegistry};

use super::history::History;

#[derive(Debug, Clone, PartialEq)]
pub enum TurnUpdate {
    Text(String),
    Reasoning(String),
    ToolStarted { id: String, name: String, args: Value },
    ToolFinished { id: String, output: String, is_error: bool },
    Usage { input: u64, output: u64, cached: u64 },
    Done { stop_reason: String },
    Error(String),
}

#[derive(Debug, Clone, Copy)]
pub struct TurnSettings {
    pub max_steps: usize,
    pub context_window: u32,
}

impl Default for TurnSettings {
    fn default() -> Self {
        Self { max_steps: 40, context_window: 128_000 }
    }
}

#[allow(async_fn_in_trait)]
pub trait ChatBackend {
    async fn chat(
        &mut self,
        config: &ProviderConfig,
        messages: &[ChatMessage],
        tools: &[ToolSpec],
        max_tokens: u32,
        cancel: CancelSignal,
        on_event: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError>;
}

pub trait KeyRotator {
    fn next(&mut self, failed: &ProviderError) -> Option<ProviderConfig>;
}

#[derive(Default)]
struct ModelReply {
    text: String,
    tool_calls: Vec<ToolCall>,
}

pub async fn run_turn<Backend: ChatBackend>(
    backend: &mut Backend,
    rotator: &mut dyn KeyRotator,
    provider: &ProviderConfig,
    history: &mut History,
    tools: &ToolRegistry,
    ctx: &ToolContext,
    settings: &TurnSettings,
    mut on_update: impl FnMut(TurnUpdate),
) {
    let mut current_provider = provider.clone();
    let specs = tools.specs();
    for _ in 0..settings.max_steps {
        if *ctx.cancel.borrow() {
            return finish(&mut on_update, "cancelled");
        }
        history.trim_to_fit(settings.context_window);
        let max_tokens = pick_max_tokens(settings.context_window, history.estimated_tokens(), DEFAULT_MAX_TOKENS);
        let reply = call_with_rotation(
            backend,
            rotator,
            &mut current_provider,
            history,
            &specs,
            max_tokens,
            ctx,
            &mut on_update,
        )
        .await;
        let reply = match reply {
            Ok(reply) => reply,
            Err(ProviderError::Cancelled) => return finish(&mut on_update, "cancelled"),
            Err(error) => return on_update(TurnUpdate::Error(error.to_string())),
        };
        let wants_tools = !reply.tool_calls.is_empty();
        record_assistant_reply(history, &reply);
        if !wants_tools {
            return finish(&mut on_update, "end_turn");
        }
        run_tool_calls(&reply.tool_calls, history, tools, ctx, &mut on_update).await;
    }
    finish(&mut on_update, "max_steps");
}

fn finish(on_update: &mut impl FnMut(TurnUpdate), stop_reason: &str) {
    on_update(TurnUpdate::Done { stop_reason: stop_reason.to_string() });
}

const MAX_LIMIT_WAIT_SECONDS: u64 = 60;
const MAX_LIMIT_WAITS: u32 = 3;

async fn call_with_rotation<Backend: ChatBackend>(
    backend: &mut Backend,
    rotator: &mut dyn KeyRotator,
    current_provider: &mut ProviderConfig,
    history: &History,
    specs: &[ToolSpec],
    max_tokens: u32,
    ctx: &ToolContext,
    on_update: &mut impl FnMut(TurnUpdate),
) -> Result<ModelReply, ProviderError> {
    let mut waits_used = 0;
    loop {
        let mut reply = ModelReply::default();
        let result = backend
            .chat(
                current_provider,
                history.messages(),
                specs,
                max_tokens,
                ctx.cancel.clone(),
                &mut |event| collect_event(event, &mut reply, on_update),
            )
            .await;
        match result {
            Ok(()) => return Ok(reply),
            Err(error @ (ProviderError::RateLimited { .. } | ProviderError::OutOfCredits)) => {
                if let Some(next_provider) = rotator.next(&error) {
                    *current_provider = next_provider;
                    continue;
                }
                let ProviderError::RateLimited { retry_after_secs: Some(seconds) } = error else { return Err(error) };
                if waits_used >= MAX_LIMIT_WAITS {
                    return Err(error);
                }
                waits_used += 1;
                let mut cancel = ctx.cancel.clone();
                tokio::select! {
                    _ = cancel.wait_for(|cancelled| *cancelled) => return Err(ProviderError::Cancelled),
                    _ = tokio::time::sleep(std::time::Duration::from_secs(seconds.min(MAX_LIMIT_WAIT_SECONDS))) => {}
                }
            }
            Err(error) => return Err(error),
        }
    }
}

fn collect_event(event: StreamEvent, reply: &mut ModelReply, on_update: &mut impl FnMut(TurnUpdate)) {
    match event {
        StreamEvent::TextDelta(delta) => {
            reply.text.push_str(&delta);
            on_update(TurnUpdate::Text(delta));
        }
        StreamEvent::ReasoningDelta(delta) => on_update(TurnUpdate::Reasoning(delta)),
        StreamEvent::ToolCallDone(call) => reply.tool_calls.push(call),
        StreamEvent::Usage { input, output, cached } => on_update(TurnUpdate::Usage { input, output, cached }),
        StreamEvent::Finished { .. } => {}
    }
}

fn record_assistant_reply(history: &mut History, reply: &ModelReply) {
    let content = if reply.text.is_empty() { None } else { Some(reply.text.clone()) };
    history.push(ChatMessage::Assistant { content, tool_calls: reply.tool_calls.clone() });
}

async fn run_tool_calls(
    calls: &[ToolCall],
    history: &mut History,
    tools: &ToolRegistry,
    ctx: &ToolContext,
    on_update: &mut impl FnMut(TurnUpdate),
) {
    for call in calls {
        let output = if *ctx.cancel.borrow() {
            ToolOutput::error("cancelled before this tool ran")
        } else {
            run_one_tool(call, tools, ctx, on_update).await
        };
        on_update(TurnUpdate::ToolFinished {
            id: call.id.clone(),
            output: output.text.clone(),
            is_error: output.is_error,
        });
        history.push(ChatMessage::Tool { tool_call_id: call.id.clone(), content: output.text });
    }
}

async fn run_one_tool(
    call: &ToolCall,
    tools: &ToolRegistry,
    ctx: &ToolContext,
    on_update: &mut impl FnMut(TurnUpdate),
) -> ToolOutput {
    let args = match parse_arguments(&call.arguments) {
        Ok(args) => args,
        Err(message) => {
            on_update(TurnUpdate::ToolStarted { id: call.id.clone(), name: call.name.clone(), args: json!({}) });
            return ToolOutput::error(message);
        }
    };
    on_update(TurnUpdate::ToolStarted { id: call.id.clone(), name: call.name.clone(), args: args.clone() });
    if let Some(refusal) = crate::tools::approval::check(ctx, &call.id, &call.name, &args).await {
        return refusal;
    }
    tools.run(&call.name, args, ctx).await
}

fn parse_arguments(raw_arguments: &str) -> Result<Value, String> {
    if raw_arguments.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(raw_arguments).map_err(|error| format!("tool arguments are not valid JSON: {error}"))
}
