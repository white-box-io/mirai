//! `browser_tech_stack`: frameworks, CSS libraries, CMS, analytics and hosting of the open page, with evidence.

use serde_json::{Value, json};

use super::page_script::run_script;

const TECH_STACK_JS: &str = include_str!("scripts/tech_stack.js");

pub(super) async fn run() -> Value {
    run_script(TECH_STACK_JS, &json!({})).await.unwrap_or_else(|error| json!({ "error": error }))
}
