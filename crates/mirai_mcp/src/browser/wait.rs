//! `browser_wait`: waits until the page is loaded, a text or element shows or goes, the address changes,
//! or the network is quiet. The page watches itself (`waitFor` in wait_check.js: page changes and load events,
//! no polling through the app) and answers the moment the wait is met.

use std::time::Duration;

use serde_json::{Value, json};

use super::target::resolve_selector;
use super::{page_call, send, text_of};

const WAIT_DEFAULT: Duration = Duration::from_secs(10);
const WAIT_MAX: Duration = Duration::from_secs(60);
/// How long one in-page watch runs; the page answers earlier the moment the wait is met.
const WATCH_CHUNK: Duration = Duration::from_secs(20);
/// Extra time for the answer to travel back before the call counts as lost.
const REPLY_MARGIN: Duration = Duration::from_secs(5);
/// Pause before watching again after the page navigated and ended the watch.
const NAVIGATION_PAUSE: Duration = Duration::from_millis(100);
const IDLE_DEFAULT_MS: u64 = 500;
const NO_PAGE_HINT: &str = "call browser_open first";

struct Wait {
    mode: &'static str,
    value: String,
    idle_ms: u64,
}

fn mode_named(name: &str) -> Option<&'static str> {
    ["selector", "gone", "text", "text_gone", "url", "load", "network_idle"].into_iter().find(|mode| *mode == name)
}

fn inferred_mode(arguments: &Value) -> &'static str {
    let has = |key: &str| text_of(arguments, key).is_some_and(|value| !value.is_empty());
    if has("ref") || has("selector") {
        "selector"
    } else if has("text") {
        "text"
    } else if has("url") {
        "url"
    } else {
        "load"
    }
}

async fn plan(arguments: &Value) -> Result<Wait, String> {
    let mode = match text_of(arguments, "until") {
        Some(name) => mode_named(&name).ok_or_else(|| format!("unknown until {name}: use selector, gone, text, text_gone, url, load or network_idle"))?,
        None => inferred_mode(arguments),
    };
    let idle_ms = arguments.get("idle_ms").and_then(Value::as_u64).unwrap_or(IDLE_DEFAULT_MS);
    let value = match mode {
        "selector" | "gone" => resolve_selector(arguments, "text").await?.ok_or("give a selector or ref")?,
        "text" | "text_gone" => text_of(arguments, "text").filter(|text| !text.is_empty()).ok_or("text is required")?,
        "url" => text_of(arguments, "url").filter(|url| !url.is_empty()).ok_or("url (a part of the address) is required")?,
        _ => String::new(),
    };
    Ok(Wait { mode, value, idle_ms })
}

fn error_text(answer: &Value) -> Option<String> {
    answer.get("error").map(|error| error.as_str().map(String::from).unwrap_or_else(|| error.to_string()))
}

fn timeout_error(wait: &Wait, seconds: u64, last_detail: &str) -> Value {
    let subject = if wait.value.is_empty() { wait.mode.to_string() } else { format!("{} {}", wait.mode, wait.value) };
    json!({ "error": format!("timed out after {seconds} s waiting for {subject}. Last state: {last_detail}") })
}

pub(super) async fn run(arguments: &Value) -> Value {
    let wait = match plan(arguments).await {
        Ok(wait) => wait,
        Err(error) => return json!({ "error": error }),
    };
    let timeout = arguments.get("timeout_ms").and_then(Value::as_u64).map(Duration::from_millis).unwrap_or(WAIT_DEFAULT).min(WAIT_MAX);
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let watch_for = remaining.min(WATCH_CHUNK).max(Duration::from_millis(1));
        let call_arguments = vec![wait.mode.to_string(), wait.value.clone(), wait.idle_ms.to_string(), watch_for.as_millis().to_string()];
        let answer = send(page_call("waitFor", call_arguments), None, watch_for + REPLY_MARGIN).await;
        let last_detail: String = match error_text(&answer) {
            Some(error) if error.contains(NO_PAGE_HINT) => return answer,
            // The page navigated while it watched (its script ended); watch again in the new page.
            Some(error) => error,
            None if answer.get("ok").and_then(Value::as_bool) == Some(true) => {
                return json!({ "done": wait.mode, "value": wait.value, "found": wait.value });
            }
            None => answer.get("detail").and_then(Value::as_str).unwrap_or_default().to_string(),
        };
        if tokio::time::Instant::now() >= deadline {
            return timeout_error(&wait, timeout.as_secs(), &last_detail);
        }
        tokio::time::sleep(NAVIGATION_PAUSE).await;
    }
}
