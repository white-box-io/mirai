//! mirai-brain tools: the project brain (`project_brain`), for every agent in every project.
//! The work is blocking SQLite and file reads, so it runs off the async threads.

use hub::{HubCall, HubHandle};
use serde_json::Value;

/// The project folder of the call (scope fills it in) or of the calling thread, and the caller's agent id.
async fn project_and_agent(hub: &HubHandle, arguments: &Value, caller_thread: Option<&str>) -> (Option<String>, String) {
    let folder = arguments.get("folder").and_then(Value::as_str).map(str::trim).filter(|folder| !folder.is_empty()).map(String::from);
    let summary = match caller_thread {
        Some(thread_id) => hub.call(HubCall::ReadThread { thread_id: thread_id.to_string() }).await.ok(),
        None => None,
    };
    let field = |key: &str| summary.as_ref().and_then(|summary| summary.get(key)).and_then(Value::as_str).map(String::from);
    (folder.or_else(|| field("cwd")), field("agent").unwrap_or_default())
}

/// Ok is plain text for the agent; Err is the error text.
pub async fn run(hub: &HubHandle, name: &str, arguments: &Value, caller_thread: Option<&str>) -> Result<String, String> {
    if !agent::context_prefs::brain_enabled() {
        return Err("The project brain is switched off in Mirai's settings. Work without it.".into());
    }
    let (folder, agent) = project_and_agent(hub, arguments, caller_thread).await;
    let Some(folder) = folder else { return Err("folder is required (no project for this session)".into()) };
    let (name, arguments, thread) = (name.to_string(), arguments.clone(), caller_thread.unwrap_or_default().to_string());
    tokio::task::spawn_blocking(move || {
        let started = std::time::Instant::now();
        let caller = project_brain::tools::Caller { agent: &agent, thread: &thread };
        let root = project_brain::feed::brain_root(std::path::Path::new(&folder)).unwrap_or_else(|| std::path::PathBuf::from(&folder));
        let answer = project_brain::tools::run(&root, &name, &arguments, caller);
        let bytes = answer.as_ref().map_or_else(String::len, String::len);
        log_call(&thread, &agent, &name, started.elapsed().as_millis(), bytes);
        answer
    })
    .await
    .unwrap_or_else(|error| Err(format!("the brain stopped: {error}")))
}

/// One line per brain call in `~/.mirai/brain-calls.jsonl`: which thread asked what, how long it took and
/// how much text it sent back, so a test can count the brain's answers next to the files agents read.
fn log_call(thread: &str, agent: &str, tool: &str, millis: u128, bytes: usize) {
    use std::io::Write;
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis());
    let line = serde_json::json!({ "time": time as u64, "thread_id": thread, "agent_id": agent, "tool": tool, "ms": millis as u64, "bytes": bytes });
    let path = paths::mirai_dir().join("brain-calls.jsonl");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_agent_gets_every_brain_tool_on_mirai_brain() {
        let always_on = agent::worker_mirai_tools::ALWAYS_ON;
        for name in project_brain::tools::NAMES {
            assert!(always_on.contains(name), "{name} is not on for every agent");
            assert_eq!(paths::mirai_servers::server_of(name), "brain", "{name}");
        }
        let listed = crate::tool_list();
        let listed: Vec<&str> = listed.as_array().unwrap().iter().filter_map(|tool| tool["name"].as_str()).filter(|name| name.starts_with("brain_")).collect();
        assert_eq!(listed, project_brain::tools::NAMES);
        let urls = paths::mirai_servers::urls_for(Some("F:\\app"), Some("t1"), Some(&agent::worker_mirai_tools::allowed_tools_for("F:\\app", false)), false);
        assert!(urls.iter().any(|(name, url)| *name == "mirai-brain" && url.contains("/mcp/brain?project=")));
    }
}
