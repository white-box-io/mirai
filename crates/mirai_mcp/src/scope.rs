//! Project scope of one MCP request: a Claude session tied to a project may only touch that folder's work.

use hub::{HubCall, HubHandle};
use paths::scope::is_inside;
use serde_json::{Value, json};

const THREAD_TOOLS: &[&str] = &[
    "thread_send", "thread_wait", "thread_read", "thread_stop", "thread_diff", "thread_delete", "thread_archive", "thread_export", "thread_rename", "thread_move",
    "thread_set_model", "thread_set_effort", "review_fix",
];

fn refusal(what: &str, scope: &str) -> Value {
    json!({ "error": format!("outside this session's project: {what} is not inside {scope}. Work only in {scope}.") })
}

fn text_of<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str).filter(|text| !text.trim().is_empty())
}

/// Fills a missing `cwd` with the scope; refuses one outside it.
fn scope_cwd(arguments: &mut Value, scope: &str) -> Result<(), Value> {
    match text_of(arguments, "cwd") {
        Some(cwd) if !is_inside(cwd, scope) => Err(refusal(cwd, scope)),
        Some(_) => Ok(()),
        None => {
            arguments["cwd"] = json!(scope);
            Ok(())
        }
    }
}

async fn thread_is_inside(hub: &HubHandle, thread_id: &str, scope: &str) -> Result<(), Value> {
    let Ok(summary) = hub.call(HubCall::ReadThread { thread_id: thread_id.to_string() }).await else { return Ok(()) };
    match summary.get("cwd").and_then(Value::as_str) {
        Some(cwd) if !is_inside(cwd, scope) => Err(refusal(&format!("thread {thread_id}"), scope)),
        _ => Ok(()),
    }
}

async fn chain_is_inside(hub: &HubHandle, chain_id: &str, scope: &str) -> Result<(), Value> {
    let Ok(listing) = hub.call(HubCall::ListChains).await else { return Ok(()) };
    let chains = listing.get("chains").and_then(Value::as_array).cloned().unwrap_or_default();
    let chain_cwd = chains.iter().find(|chain| chain.get("chainId").and_then(Value::as_str) == Some(chain_id)).and_then(|chain| chain.get("cwd").and_then(Value::as_str));
    match chain_cwd {
        Some(cwd) if !is_inside(cwd, scope) => Err(refusal(&format!("chain {chain_id}"), scope)),
        _ => Ok(()),
    }
}

fn is_scoped_office_tool(name: &str) -> bool {
    ["office_", "rules_", "todo_", "lesson"].iter().any(|prefix| name.starts_with(prefix)) || name == "repo_map"
}

/// Checks the call against the scope and returns the arguments to run with (cwd defaulted), or the refusal.
pub async fn prepare(hub: &HubHandle, name: &str, arguments: &Value, scope: &str) -> Result<Value, Value> {
    let mut arguments = arguments.clone();
    match name {
        "task_start" | "task_chain" | "thread_new" => scope_cwd(&mut arguments, scope)?,
        "task_batch" => {
            if let Some(tasks) = arguments.get_mut("tasks").and_then(Value::as_array_mut) {
                for task in tasks {
                    scope_cwd(task, scope)?;
                }
            }
        }
        "chain_cancel" | "chain_resume" => {
            if let Some(chain_id) = text_of(&arguments, "chain_id") {
                chain_is_inside(hub, chain_id, scope).await?;
            }
        }
        _ if THREAD_TOOLS.contains(&name) => {
            if let Some(thread_id) = text_of(&arguments, "thread_id") {
                thread_is_inside(hub, thread_id, scope).await?;
            }
            if let Some(folder) = text_of(&arguments, "folder") {
                if !is_inside(folder, scope) {
                    return Err(refusal(folder, scope));
                }
            }
        }
        // The brain is the session's project, whatever folder the agent names (a subfolder would start a second brain).
        _ if name.starts_with("brain_") => arguments["folder"] = json!(scope),
        _ if is_scoped_office_tool(name) => match text_of(&arguments, "folder") {
            Some(folder) if is_inside(folder, scope) => {}
            Some(folder) => return Err(refusal(folder, scope)),
            None => arguments["folder"] = json!(scope),
        },
        _ => {}
    }
    Ok(arguments)
}

fn keep_inside(reply: &mut Value, list_key: &str, scope: &str) {
    if let Some(rows) = reply.get_mut(list_key).and_then(Value::as_array_mut) {
        rows.retain(|row| row.get("cwd").and_then(Value::as_str).is_some_and(|cwd| is_inside(cwd, scope)));
    }
}

/// Listings show only the scope's own threads, reviews and chains.
pub fn filter_reply(name: &str, mut reply: Value, scope: &str) -> Value {
    match name {
        "threads_list" => keep_inside(&mut reply, "threads", scope),
        "review_list" => keep_inside(&mut reply, "waiting", scope),
        "chain_list" => keep_inside(&mut reply, "chains", scope),
        _ => {}
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_cwd_becomes_the_scope() {
        let mut arguments = json!({ "prompt": "x" });
        assert!(scope_cwd(&mut arguments, "F:\\app").is_ok());
        assert_eq!(arguments["cwd"], "F:\\app");
    }

    #[test]
    fn cwd_outside_is_refused() {
        let mut arguments = json!({ "cwd": "F:\\other" });
        let refused = scope_cwd(&mut arguments, "F:\\app").unwrap_err();
        assert!(refused["error"].as_str().unwrap().contains("outside this session's project"));
        assert!(scope_cwd(&mut json!({ "cwd": "f:/APP/sub" }), "F:\\app").is_ok());
    }

    #[test]
    fn listings_keep_only_scope_rows() {
        let reply = json!({ "threads": [{ "cwd": "F:\\app\\x" }, { "cwd": "F:\\other" }, {}] });
        let filtered = filter_reply("threads_list", reply, "F:\\app");
        assert_eq!(filtered["threads"].as_array().unwrap().len(), 1);
    }
}
