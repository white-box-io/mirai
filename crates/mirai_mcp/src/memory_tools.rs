//! mirai-memory tools: read the global and project rules, and set them (threads you started yourself only,
//! see `agent::worker_mirai_tools::PARENTLESS_ONLY`).

use anyhow::Result;
use hub::{HubCall, HubHandle, ProjectCall};
use serde_json::{Value, json};

fn text(arguments: &Value, key: &str) -> Option<String> {
    arguments.get(key).and_then(Value::as_str).map(String::from)
}

fn missing(what: &str) -> Result<Value> {
    Ok(json!({ "error": format!("{what} is required") }))
}

fn is_global(arguments: &Value) -> bool {
    text(arguments, "scope").is_some_and(|scope| scope.trim().eq_ignore_ascii_case("global"))
}

pub async fn run(hub: &HubHandle, name: &str, arguments: &Value) -> Result<Value> {
    let Some(folder) = text(arguments, "folder") else { return missing("folder") };
    match name {
        "rules_get" => {
            let rules = if is_global(arguments) { agent::brain::global_rules() } else { hub.read().project_rules(&folder) };
            Ok(json!({ "scope": if is_global(arguments) { "global" } else { "project" }, "tokens": agent::project_memory::estimate_tokens(&rules), "text": rules }))
        }
        _ => {
            let Some(rules) = text(arguments, "text") else { return missing("text") };
            if is_global(arguments) {
                if rules.trim().is_empty() {
                    return Ok(json!({ "error": "global rules cannot be empty" }));
                }
                std::fs::create_dir_all(paths::mirai_dir())?;
                crate::tools::write_rules_file(&rules)?;
                return Ok(json!({ "saved": true, "file": paths::rules_file() }));
            }
            hub.call(HubCall::Project(ProjectCall::SetRules { folder, rules })).await
        }
    }
}
