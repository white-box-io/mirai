use super::*;

/// Codex app-server notification -> ACP `session/update` body.
pub(super) fn codex_to_acp_update(method: &str, params: &Value) -> Option<Value> {
    let text_of = |key: &str| params.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    match method {
        "item/agentMessage/delta" => Some(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text_of("delta") } })),
        "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
            Some(json!({ "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": text_of("delta") } }))
        }
        "item/started" | "item/completed" => codex_item_update(method == "item/started", params.get("item")?),
        "turn/plan/updated" => {
            let entries: Vec<Value> = params
                .get("plan")?
                .as_array()?
                .iter()
                .map(|step| {
                    let status = match step.get("status").and_then(Value::as_str) {
                        Some("completed") => "completed",
                        Some("inProgress") | Some("in_progress") => "in_progress",
                        _ => "pending",
                    };
                    json!({ "content": step.get("step").and_then(Value::as_str).unwrap_or_default(), "status": status })
                })
                .collect();
            Some(json!({ "sessionUpdate": "plan", "entries": entries }))
        }
        "thread/tokenUsage/updated" => {
            let usage = params.get("tokenUsage")?;
            Some(json!({
                "sessionUpdate": "usage_update",
                "used": usage.pointer("/last/totalTokens"),
                "size": usage.get("modelContextWindow"),
            }))
        }
        "error" => Some(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": format!("\n[codex error] {}", params.pointer("/error/message").and_then(Value::as_str).unwrap_or("unknown")) } })),
        _ => None,
    }
}

pub(super) fn codex_item_update(started: bool, item: &Value) -> Option<Value> {
    let id = item.get("id")?.as_str()?;
    let (kind, title, paths): (&str, String, Vec<String>) = match item.get("type")?.as_str()? {
        "commandExecution" => ("execute", item.get("command").and_then(Value::as_str).unwrap_or("command").to_string(), vec![]),
        "fileChange" => {
            let paths: Vec<String> = item
                .get("changes")
                .and_then(Value::as_array)
                .map(|changes| changes.iter().filter_map(|change| change.get("path")?.as_str().map(String::from)).collect())
                .unwrap_or_default();
            ("edit", paths.join(", "), paths)
        }
        "mcpToolCall" => {
            let server = item.get("server").and_then(Value::as_str).unwrap_or("mcp");
            let tool = item.get("tool").and_then(Value::as_str).unwrap_or("tool");
            ("other", format!("{server}.{tool}"), vec![])
        }
        "webSearch" => ("fetch", "web search".to_string(), vec![]),
        _ => return None,
    };
    let locations: Vec<Value> = paths.iter().map(|path| json!({ "path": path })).collect();
    if started {
        return Some(json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": title, "kind": kind, "status": "in_progress", "locations": locations }));
    }
    let failed = matches!(item.get("status").and_then(Value::as_str), Some("failed") | Some("declined"));
    // Codex sends unified diffs; pass them on as ACP-style diff content.
    let diffs: Vec<Value> = item
        .get("changes")
        .and_then(Value::as_array)
        .map(|changes| {
            changes
                .iter()
                .map(|change| json!({ "type": "diff", "path": change.get("path"), "unifiedDiff": change.get("diff") }))
                .collect()
        })
        .unwrap_or_default();
    Some(json!({
        "sessionUpdate": "tool_call_update", "toolCallId": id,
        "status": if failed { "failed" } else { "completed" },
        "locations": locations, "content": diffs
    }))
}

/// Full-access mode for Codex: accept every approval it still asks for.
pub(super) fn answer_codex_request(method: &str) -> Value {
    match method {
        "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => json!({ "decision": "acceptForSession" }),
        "applyPatchApproval" | "execCommandApproval" => json!({ "decision": "approved_for_session" }),
        _ => json!({}),
    }
}
