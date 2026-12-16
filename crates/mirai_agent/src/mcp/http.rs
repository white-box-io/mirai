//! One JSON-RPC POST over curl, like the provider client, so no new HTTP stack is needed.
//! Headers go in a temp file, never on the command line, since a server's headers can hold a key.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::provider::CancelSignal;

#[cfg(windows)]
const CURL_PROGRAM: &str = "curl.exe";
#[cfg(not(windows))]
const CURL_PROGRAM: &str = "curl";
/// curl's exit code when nothing listens at the address (a pool restarted, a server closed).
const CURL_NO_CONNECTION: i32 = 7;

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().rev().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    pub fn is_event_stream(&self) -> bool {
        self.header("content-type").is_some_and(|kind| kind.to_ascii_lowercase().contains("text/event-stream"))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HttpError {
    Cancelled,
    /// Nothing answered at the address.
    NoConnection(String),
    Failed(String),
}

struct TempFiles(Vec<PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        self.0.iter().for_each(|path| {
            let _ = std::fs::remove_file(path);
        });
    }
}

/// POSTs `body`. `complete` is asked after each chunk, so an event stream that stays open after the
/// answer arrives does not hold the call until `max_time`.
pub async fn post(
    url: &str,
    headers: &[(String, String)],
    body: &str,
    max_time: Duration,
    cancel: &mut CancelSignal,
    complete: impl Fn(&Reply) -> bool,
) -> Result<Reply, HttpError> {
    let unique = format!("{}-{}", std::process::id(), REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed));
    let folder = std::env::temp_dir();
    let header_path = folder.join(format!("mirai-agent-mcp-headers-{unique}.txt"));
    let body_path = folder.join(format!("mirai-agent-mcp-body-{unique}.json"));
    let _temp_files = TempFiles(vec![header_path.clone(), body_path.clone()]);
    let header_text: String = headers.iter().map(|(name, value)| format!("{name}: {value}\n")).collect();
    std::fs::write(&header_path, header_text).map_err(failed)?;
    std::fs::write(&body_path, body).map_err(failed)?;

    let mut command = Command::new(CURL_PROGRAM);
    command
        .args(["-sS", "-N", "-i", "--http1.1", "--connect-timeout", "10", "-X", "POST"])
        .arg("--max-time")
        .arg(max_time.as_secs().max(1).to_string())
        .args(["-H", "Expect:"])
        .arg("-H")
        .arg(format!("@{}", header_path.display()))
        .arg("--data-binary")
        .arg(format!("@{}", body_path.display()))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    hide_console_window(&mut command);
    let mut child = command.spawn().map_err(failed)?;
    let Some(mut stdout) = child.stdout.take() else { return Err(HttpError::Failed("curl gave no output pipe".into())) };

    let mut raw: Vec<u8> = Vec::new();
    let mut buffer = vec![0u8; 8192];
    loop {
        let read_count = tokio::select! {
            _ = cancel.wait_for(|cancelled| *cancelled) => return Err(HttpError::Cancelled),
            read = stdout.read(&mut buffer) => read.map_err(failed)?,
        };
        if read_count == 0 {
            break;
        }
        raw.extend_from_slice(&buffer[..read_count]);
        if let Some(reply) = parse_reply(&raw)
            && complete(&reply)
        {
            return Ok(reply);
        }
    }
    let exit_code = child.wait().await.ok().and_then(|exit| exit.code());
    if let Some(reply) = parse_reply(&raw) {
        return Ok(reply);
    }
    let mut message = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut message).await;
    }
    let message = if message.trim().is_empty() { "no response from server".to_string() } else { message.trim().to_string() };
    if exit_code == Some(CURL_NO_CONNECTION) { Err(HttpError::NoConnection(message)) } else { Err(HttpError::Failed(message)) }
}

/// Status, headers and body of curl's `-i` output, skipping interim 1xx blocks. None until the head is whole.
pub fn parse_reply(raw: &[u8]) -> Option<Reply> {
    let mut rest = raw;
    loop {
        let end = rest.windows(4).position(|window| window == b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&rest[..end]).to_string();
        rest = &rest[end + 4..];
        let mut lines = head.lines();
        let status: u16 = lines.next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).unwrap_or(0);
        if (100..200).contains(&status) {
            continue;
        }
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
            .collect();
        return Some(Reply { status, headers, body: String::from_utf8_lossy(rest).to_string() });
    }
}

#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_command: &mut Command) {}

fn failed(error: impl std::fmt::Display) -> HttpError {
    HttpError::Failed(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reads_status_headers_and_body() {
        let reply = parse_reply(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nMcp-Session-Id: abc\r\n\r\n{\"x\":1}").unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.header("mcp-session-id"), Some("abc"));
        assert_eq!(reply.body, "{\"x\":1}");
        assert!(!reply.is_event_stream());
    }

    #[::core::prelude::v1::test]
    fn skips_continue_and_waits_for_whole_head() {
        assert_eq!(parse_reply(b"HTTP/1.1 200 OK\r\nA: b"), None);
        let reply = parse_reply(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 202 Accepted\r\nContent-Type: text/event-stream\r\n\r\n").unwrap();
        assert_eq!(reply.status, 202);
        assert!(reply.is_event_stream());
    }
}
