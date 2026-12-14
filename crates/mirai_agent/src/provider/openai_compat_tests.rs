use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use super::*;

const CALL_DELTA_1: &str = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_7","function":{"name":"read_file","arguments":"{\"pa"}}]}}]}"#;
const CALL_DELTA_2: &str = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"th\":\"src/"}}]}}]}"#;
const CALL_DELTA_3: &str = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"a.rs\"}"}}]},"finish_reason":"tool_calls"}]}"#;
const USAGE_CHUNK: &str = r#"{"choices":[],"usage":{"prompt_tokens":21,"completion_tokens":8,"prompt_tokens_details":{"cached_tokens":5}}}"#;

fn run_async<T>(future: impl std::future::Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(future)
}

async fn read_request(socket: &mut TcpStream) -> String {
    let mut received: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let count = socket.read(&mut buffer).await.unwrap();
        received.extend_from_slice(&buffer[..count]);
        if count == 0 || request_is_complete(&received) {
            return String::from_utf8_lossy(&received).into_owned();
        }
    }
}

fn request_is_complete(received: &[u8]) -> bool {
    let text = String::from_utf8_lossy(received);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let length = head
        .lines()
        .find_map(|line| line.to_lowercase().strip_prefix("content-length:").map(|value| value.trim().parse::<usize>().unwrap_or(0)))
        .unwrap_or(0);
    body.len() >= length
}

async fn serve_once(pieces: Vec<Vec<u8>>, head: &'static str) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        socket.write_all(head.as_bytes()).await.unwrap();
        for piece in pieces {
            socket.write_all(&piece).await.unwrap();
            socket.flush().await.unwrap();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        socket.shutdown().await.unwrap();
        request
    });
    (base_url, handle)
}

fn sse(payload: &str) -> Vec<u8> {
    format!("data: {payload}\r\n\r\n").into_bytes()
}

fn config_for(base_url: String) -> ProviderConfig {
    ProviderConfig {
        base_url,
        api_key: "sk-test".into(),
        model: "test/model".into(),
        extra_headers: vec![("X-Title".into(), "Mirai".into())],
    }
}

async fn collect_events(config: &ProviderConfig) -> (Result<(), ProviderError>, Vec<StreamEvent>) {
    let (_keep_open, cancel) = watch::channel(false);
    let mut events = Vec::new();
    let messages = [ChatMessage::User { content: "hi".into() }];
    let result = stream_chat(config, &messages, &[], 256, cancel, |event| events.push(event)).await;
    (result, events)
}

#[::core::prelude::v1::test]
fn streams_text_tool_call_and_usage() {
    run_async(async {
        let text_event = sse(r#"{"choices":[{"delta":{"content":"Hel"}}]}"#);
        let (first_half, second_half) = text_event.split_at(20);
        let pieces = vec![
            first_half.to_vec(),
            second_half.to_vec(),
            b": keep-alive\r\n\r\n".to_vec(),
            sse(r#"{"choices":[{"delta":{"content":"lo"}}]}"#),
            sse(CALL_DELTA_1),
            sse(CALL_DELTA_2),
            sse(CALL_DELTA_3),
            sse(USAGE_CHUNK),
            b"data: [DONE]\r\n\r\n".to_vec(),
        ];
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
        let (base_url, server) = serve_once(pieces, head).await;

        let (result, events) = collect_events(&config_for(base_url)).await;
        let request = server.await.unwrap();

        assert_eq!(result, Ok(()));
        assert_eq!(events[0], StreamEvent::TextDelta("Hel".into()));
        assert_eq!(events[1], StreamEvent::TextDelta("lo".into()));
        let expected_call = ToolCall { id: "call_7".into(), name: "read_file".into(), arguments: "{\"path\":\"src/a.rs\"}".into() };
        assert_eq!(events[2], StreamEvent::ToolCallDone(expected_call));
        assert_eq!(events[3], StreamEvent::Usage { input: 21, output: 8, cached: 5 });
        assert_eq!(events[4], StreamEvent::Finished { reason: "tool_calls".into() });
        assert_eq!(events.len(), 5);
        assert!(request.starts_with("POST /v1/chat/completions"));
        assert!(request.contains("Bearer sk-test"));
        assert!(request.contains("X-Title: Mirai"));
        assert!(request.contains("\"stream\":true"));
        assert!(request.contains("\"include_usage\":true"));
        assert!(request.contains("\"max_tokens\":256"));
    });
}

#[::core::prelude::v1::test]
fn maps_429_to_rate_limited() {
    run_async(async {
        let head = "HTTP/1.1 429 Too Many Requests\r\nConnection: close\r\n\r\n";
        let (base_url, server) = serve_once(vec![b"{\"error\":\"slow down\"}".to_vec()], head).await;
        let (result, events) = collect_events(&config_for(base_url)).await;
        server.await.unwrap();
        assert_eq!(result, Err(ProviderError::RateLimited { retry_after_secs: None }));
        assert!(events.is_empty());
    });
}

#[::core::prelude::v1::test]
fn maps_credit_message_to_out_of_credits() {
    run_async(async {
        let head = "HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n";
        let (base_url, server) = serve_once(vec![b"{\"error\":\"Insufficient credits\"}".to_vec()], head).await;
        let (result, _events) = collect_events(&config_for(base_url)).await;
        server.await.unwrap();
        assert_eq!(result, Err(ProviderError::OutOfCredits));
    });
}

#[::core::prelude::v1::test]
fn keeps_status_and_snippet_for_other_errors() {
    run_async(async {
        let head = "HTTP/1.1 500 Internal Server Error\r\nConnection: close\r\n\r\n";
        let (base_url, server) = serve_once(vec![b"boom".to_vec()], head).await;
        let (result, _events) = collect_events(&config_for(base_url)).await;
        server.await.unwrap();
        assert_eq!(result, Err(ProviderError::Http { status: 500, body_snippet: "boom".into() }));
    });
}

#[::core::prelude::v1::test]
fn refused_connection_is_network_error() {
    run_async(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        drop(listener);
        let (result, _events) = collect_events(&config_for(base_url)).await;
        assert!(matches!(result, Err(ProviderError::Network(_))));
    });
}

#[::core::prelude::v1::test]
fn openrouter_config_has_base_url_and_headers() {
    let config = openrouter("key", "a/b");
    assert_eq!(config.base_url, "https://openrouter.ai/api/v1");
    assert!(config.extra_headers.iter().any(|(name, value)| name == "X-Title" && value == "Mirai"));
    assert!(config.extra_headers.iter().any(|(name, _)| name == "HTTP-Referer"));
}
