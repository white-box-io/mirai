use serde_json::{Value, json};
use tokio::sync::watch;

use super::curl_transport::{HttpPost, post_streaming};
use super::error::{ProviderError, error_from_http};
use super::reply_assembler::ReplyAssembler;
use super::sse::{SseEvent, SseParser};
use super::types::{ChatMessage, StreamEvent, ToolSpec};

pub type CancelSignal = watch::Receiver<bool>;

#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub extra_headers: Vec<(String, String)>,
}

pub fn openrouter(api_key: &str, model: &str) -> ProviderConfig {
    ProviderConfig {
        base_url: "https://openrouter.ai/api/v1".to_string(),
        api_key: api_key.to_string(),
        model: model.to_string(),
        extra_headers: vec![
            ("HTTP-Referer".to_string(), "https://mirai.app".to_string()),
            ("X-Title".to_string(), "Mirai".to_string()),
        ],
    }
}

pub async fn stream_chat(
    config: &ProviderConfig,
    messages: &[ChatMessage],
    tools: &[ToolSpec],
    max_tokens: u32,
    mut cancel: CancelSignal,
    mut on_event: impl FnMut(StreamEvent),
) -> Result<(), ProviderError> {
    let body = build_request_body(config, messages, tools, max_tokens).to_string();
    let url = format!("{}/chat/completions", config.base_url.trim_end_matches('/'));
    let headers = build_headers(config);
    let request = HttpPost { url: &url, headers: &headers, body: &body };

    let mut parser = SseParser::new();
    let mut assembler = ReplyAssembler::default();
    let mut error_body: Vec<u8> = Vec::new();
    let mut last_status = 0u16;

    let mut on_body = |status: u16, chunk: &[u8]| -> Result<(), ProviderError> {
        last_status = status;
        if !(200..300).contains(&status) {
            error_body.extend_from_slice(chunk);
            return Ok(());
        }
        for event in parser.feed(chunk) {
            handle_sse_event(event, &mut assembler, &mut on_event)?;
        }
        Ok(())
    };
    let retry_after_secs = post_streaming(&request, &mut cancel, &mut on_body).await?;

    if !(200..300).contains(&last_status) {
        return Err(error_from_http(last_status, &String::from_utf8_lossy(&error_body), retry_after_secs));
    }
    for event in parser.finish() {
        handle_sse_event(event, &mut assembler, &mut on_event)?;
    }
    assembler.finish(&mut on_event);
    Ok(())
}

fn handle_sse_event(
    event: SseEvent,
    assembler: &mut ReplyAssembler,
    on_event: &mut impl FnMut(StreamEvent),
) -> Result<(), ProviderError> {
    match event {
        SseEvent::Data(payload) => assembler.handle_payload(&payload, on_event),
        SseEvent::Done => {
            assembler.finish(on_event);
            Ok(())
        }
    }
}

fn build_request_body(config: &ProviderConfig, messages: &[ChatMessage], tools: &[ToolSpec], max_tokens: u32) -> Value {
    let mut body = json!({
        "model": config.model,
        "messages": messages.iter().map(ChatMessage::to_json).collect::<Vec<_>>(),
        "stream": true,
        "stream_options": {"include_usage": true},
        "max_tokens": max_tokens,
    });
    if !tools.is_empty() {
        body["tools"] = tools.iter().map(ToolSpec::to_json).collect();
    }
    body
}

fn build_headers(config: &ProviderConfig) -> Vec<(String, String)> {
    let mut headers = vec![
        ("Authorization".to_string(), format!("Bearer {}", config.api_key)),
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "text/event-stream".to_string()),
    ];
    headers.extend(config.extra_headers.iter().cloned());
    headers
}
