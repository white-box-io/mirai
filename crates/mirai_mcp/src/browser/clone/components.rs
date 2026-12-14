//! `browser_components`: repeated structures on the open page (cards, list items, nav links, buttons).

use serde_json::{Value, json};

use super::page_script::run_script;

const COMPONENTS_JS: &str = include_str!("scripts/components.js");

pub(super) async fn run() -> Value {
    run_script(COMPONENTS_JS, &json!({})).await.unwrap_or_else(|error| json!({ "error": error }))
}
