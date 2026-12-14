use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};
use tokio::sync::watch;

use super::error::ProviderError;
use super::http_head::{HeadParser, HeadProgress};

#[cfg(windows)]
const CURL_PROGRAM: &str = "curl.exe";
#[cfg(not(windows))]
const CURL_PROGRAM: &str = "curl";

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct HttpPost<'a> {
    pub url: &'a str,
    pub headers: &'a [(String, String)],
    pub body: &'a str,
}

struct TempFiles(Vec<PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        self.0.iter().for_each(|path| {
            let _ = std::fs::remove_file(path);
        });
    }
}

pub async fn post_streaming(
    request: &HttpPost<'_>,
    cancel: &mut watch::Receiver<bool>,
    on_body: &mut impl FnMut(u16, &[u8]) -> Result<(), ProviderError>,
) -> Result<Option<u64>, ProviderError> {
    let (temp_files, header_path, body_path) = write_request_files(request)?;
    let mut child = spawn_curl(request.url, &header_path, &body_path)?;
    let result = read_response(&mut child, cancel, on_body).await;
    drop(temp_files);
    result
}

fn write_request_files(request: &HttpPost<'_>) -> Result<(TempFiles, PathBuf, PathBuf), ProviderError> {
    let unique = format!("{}-{}", std::process::id(), REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed));
    let folder = std::env::temp_dir();
    let header_path = folder.join(format!("mirai-agent-headers-{unique}.txt"));
    let body_path = folder.join(format!("mirai-agent-body-{unique}.json"));
    let temp_files = TempFiles(vec![header_path.clone(), body_path.clone()]);
    let header_text: String = request.headers.iter().map(|(name, value)| format!("{name}: {value}\n")).collect();
    std::fs::write(&header_path, header_text).map_err(network_error)?;
    std::fs::write(&body_path, request.body).map_err(network_error)?;
    Ok((temp_files, header_path, body_path))
}

fn spawn_curl(url: &str, header_path: &PathBuf, body_path: &PathBuf) -> Result<Child, ProviderError> {
    let mut command = Command::new(CURL_PROGRAM);
    command
        .args(["-sS", "-N", "-i", "--http1.1", "--connect-timeout", "30", "--speed-limit", "1", "--speed-time", "120", "-X", "POST"])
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
    command.spawn().map_err(network_error)
}

#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_command: &mut Command) {}

async fn read_response(
    child: &mut Child,
    cancel: &mut watch::Receiver<bool>,
    on_body: &mut impl FnMut(u16, &[u8]) -> Result<(), ProviderError>,
) -> Result<Option<u64>, ProviderError> {
    let Some(mut stdout) = child.stdout.take() else {
        return Err(ProviderError::Network("curl gave no output pipe".into()));
    };
    let mut head = HeadParser::default();
    let mut status: Option<u16> = None;
    let mut retry_after_secs: Option<u64> = None;
    let mut buffer = vec![0u8; 8192];
    loop {
        let read_count = tokio::select! {
            _ = cancel.wait_for(|cancelled| *cancelled) => return Err(ProviderError::Cancelled),
            read = stdout.read(&mut buffer) => read.map_err(network_error)?,
        };
        if read_count == 0 {
            break;
        }
        status = deliver_chunk(&mut head, status, &mut retry_after_secs, &buffer[..read_count], on_body)?;
    }
    let exit_code = child.wait().await.ok().and_then(|exit| exit.code());
    if let Some(error) = timeout_error(exit_code, status.is_some()) {
        return Err(error);
    }
    if status.is_none() {
        return Err(ProviderError::Network(read_stderr(child).await));
    }
    Ok(retry_after_secs)
}

const CURL_TIMEOUT_EXIT: i32 = 28;

fn timeout_error(exit_code: Option<i32>, got_response: bool) -> Option<ProviderError> {
    if exit_code != Some(CURL_TIMEOUT_EXIT) {
        return None;
    }
    let message = if got_response { "stream stalled: no data for 120 s" } else { "connection timed out" };
    Some(ProviderError::Network(message.into()))
}

fn deliver_chunk(
    head: &mut HeadParser,
    status: Option<u16>,
    retry_after_secs: &mut Option<u64>,
    chunk: &[u8],
    on_body: &mut impl FnMut(u16, &[u8]) -> Result<(), ProviderError>,
) -> Result<Option<u16>, ProviderError> {
    if let Some(known_status) = status {
        on_body(known_status, chunk)?;
        return Ok(status);
    }
    match head.feed(chunk) {
        HeadProgress::NeedMore => Ok(None),
        HeadProgress::Ready { status, retry_after_secs: header_value, body_start } => {
            *retry_after_secs = header_value;
            if !body_start.is_empty() {
                on_body(status, &body_start)?;
            }
            Ok(Some(status))
        }
    }
}

async fn read_stderr(child: &mut Child) -> String {
    let mut message = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut message).await;
    }
    let trimmed = message.trim();
    if trimmed.is_empty() { "no response from server".to_string() } else { trimmed.to_string() }
}

fn network_error(error: impl std::fmt::Display) -> ProviderError {
    ProviderError::Network(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn exit_28_after_response_is_a_stall() {
        let error = timeout_error(Some(28), true);
        assert_eq!(error, Some(ProviderError::Network("stream stalled: no data for 120 s".into())));
    }

    #[::core::prelude::v1::test]
    fn exit_28_without_response_is_a_connect_timeout() {
        assert_eq!(timeout_error(Some(28), false), Some(ProviderError::Network("connection timed out".into())));
    }

    #[::core::prelude::v1::test]
    fn other_exits_are_not_timeouts() {
        assert_eq!(timeout_error(Some(0), true), None);
        assert_eq!(timeout_error(None, true), None);
    }
}
