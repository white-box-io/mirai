//! `browser_design_tokens`: colours, fonts, spacing, radii, shadows and breakpoints of the open page.

use serde_json::{Value, json};

use super::page_script::run_script;

const DESIGN_TOKENS_JS: &str = include_str!("scripts/design_tokens.js");

pub(super) async fn read_tokens() -> Result<Value, String> {
    run_script(DESIGN_TOKENS_JS, &json!({})).await
}

pub(super) async fn run() -> Value {
    read_tokens().await.unwrap_or_else(|error| json!({ "error": error }))
}
