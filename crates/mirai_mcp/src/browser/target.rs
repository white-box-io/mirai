//! Lets tools aim at an element by `ref` (from browser_snapshot, e.g. "e12") or by its visible text,
//! not only by CSS selector. Both turn into a selector before the tool runs.

use serde_json::{Value, json};

use super::{REPLY_LIMIT, page_call, send, text_of};

const TARGETED_TOOLS: [&str; 7] = ["browser_click", "browser_type", "browser_press", "browser_scroll", "browser_select", "browser_hover", "browser_inspect"];

pub(super) fn selector_for_ref(reference: &str) -> Result<String, String> {
    let valid = !reference.is_empty() && reference.chars().all(|letter| letter.is_ascii_alphanumeric());
    if !valid {
        return Err(format!("ref {reference} is not a ref from browser_snapshot"));
    }
    Ok(format!("[data-mirai-ref=\"{reference}\"]"))
}

async fn selector_for_text(visible_text: &str) -> Result<String, String> {
    let answer = send(page_call("findByText", vec![visible_text.to_string()]), None, REPLY_LIMIT).await;
    if let Some(error) = answer.get("error") {
        return Err(error.as_str().map(String::from).unwrap_or_else(|| error.to_string()));
    }
    answer.get("selector").and_then(Value::as_str).map(String::from).ok_or_else(|| "no element found for that text".to_string())
}

fn non_empty(arguments: &Value, key: &str) -> Option<String> {
    text_of(arguments, key).filter(|value| !value.is_empty())
}

/// The selector for `ref`, else `selector`, else the element showing `text_key`'s text. None when nothing names one.
pub(super) async fn resolve_selector(arguments: &Value, text_key: &str) -> Result<Option<String>, String> {
    if let Some(reference) = non_empty(arguments, "ref") {
        return selector_for_ref(&reference).map(Some);
    }
    if let Some(selector) = non_empty(arguments, "selector") {
        return Ok(Some(selector));
    }
    match non_empty(arguments, text_key) {
        Some(visible_text) => selector_for_text(&visible_text).await.map(Some),
        None => Ok(None),
    }
}

/// `browser_type` uses `text` for what to type, so its visible-text target is called `label`.
fn text_key_for(tool: &str) -> &'static str {
    if tool == "browser_type" { "label" } else { "text" }
}

/// The tool's arguments with `selector` filled in from `ref` or visible text.
pub(super) async fn with_selector(tool: &str, arguments: &Value) -> Result<Value, String> {
    if !TARGETED_TOOLS.contains(&tool) {
        return Ok(arguments.clone());
    }
    let mut resolved = arguments.clone();
    if let Some(selector) = resolve_selector(arguments, text_key_for(tool)).await? {
        resolved["selector"] = json!(selector);
    }
    Ok(resolved)
}
