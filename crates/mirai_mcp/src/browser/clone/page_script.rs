//! Talking to the page: run a script file in it, open an address, send a DevTools call.

use std::time::Duration;

use browser_bridge::BrowserCommand;
use serde_json::{Value, json};

use crate::browser::{REPLY_LIMIT, send};

const OPEN_LIMIT: Duration = Duration::from_secs(45);

fn error_text(answer: &Value) -> Option<String> {
    answer.get("error").map(|error| error.as_str().map(String::from).unwrap_or_else(|| error.to_string()))
}

/// Runs a JavaScript expression in the open page and returns its value.
pub(super) async fn eval_expression(expression: &str) -> Result<Value, String> {
    let answer = send(BrowserCommand::Eval { script: expression.to_string() }, None, REPLY_LIMIT).await;
    if let Some(error) = error_text(&answer) {
        return Err(error);
    }
    answer.get("result").cloned().ok_or_else(|| "the page gave no result".to_string())
}

/// Runs a script file (an `async (input) => {...}` expression) with `input` and returns what it returns.
pub(super) async fn run_script(script_source: &str, input: &Value) -> Result<Value, String> {
    eval_expression(&format!("({script_source})({input})")).await
}

/// Opens the address and waits until it has loaded.
pub(super) async fn open_page(url: &str) -> Result<(), String> {
    let answer = send(BrowserCommand::Open { url: url.to_string() }, None, OPEN_LIMIT).await;
    match error_text(&answer) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub(super) async fn devtools_call(method: &str, params: Value) -> Result<Value, String> {
    let command = BrowserCommand::Cdp { method: method.to_string(), params };
    let answer = send(command, None, REPLY_LIMIT).await;
    if let Some(error) = error_text(&answer) {
        return Err(error);
    }
    Ok(answer.get("result").cloned().unwrap_or_else(|| json!({})))
}
