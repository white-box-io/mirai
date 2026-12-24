use super::*;

/// `caller_thread` is the Mirai thread that asks (`thread=` in the link); None for a session without one.
pub async fn call_tool(hub: &HubHandle, params: &Value, scope: Option<&str>, caller_thread: Option<&str>) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let arguments = params.get("arguments").cloned().unwrap_or_default();
    let outcome = match scope {
        Some(scope) => run_scoped_tool(hub, name, &arguments, scope, caller_thread).await,
        None => run_tool_as(hub, name, &arguments, caller_thread).await,
    };
    let (body, is_error) = match outcome {
        Ok(value) => {
            let is_error = value.get("error").is_some_and(|error| !error.is_null()) && value.get("threadId").is_none();
            let value = match name {
                "threads_list" => capped_list(value, "threads", &arguments, 15),
                "review_list" => capped_list(value, "waiting", &arguments, 5),
                _ => crate::context_tools::trim_result(name, value),
            };
            (value, is_error)
        }
        Err(error) => (json!({ "error": error.to_string() }), true),
    };
    // Plain-text answers (the brain's) go out as they are, not as a JSON string full of \n escapes.
    let text = match body {
        Value::String(text) => text,
        other => serde_json::to_string(&other).unwrap_or_default(),
    };
    let text = super::inbox::append_inbox(hub, caller_thread, text).await;
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

pub(super) async fn run_scoped_tool(hub: &HubHandle, name: &str, arguments: &Value, scope: &str, caller_thread: Option<&str>) -> Result<Value> {
    let arguments = match crate::scope::prepare(hub, name, arguments, scope).await {
        Ok(arguments) => arguments,
        Err(refusal) => return Ok(refusal),
    };
    let reply = run_tool_as(hub, name, &arguments, caller_thread).await?;
    Ok(crate::scope::filter_reply(name, reply, scope))
}

/// Usable workers as short rows, limited ones as id + reset time. `detailed` returns every field.
pub(super) fn compact_agents(reply: Value, detailed: bool) -> Value {
    if detailed {
        return reply;
    }
    let text_of = |agent: &Value, key: &str| agent.get(key).cloned().unwrap_or(Value::Null);
    let mut usable = Vec::new();
    let mut limited = Vec::new();
    for agent in reply.get("agents").and_then(Value::as_array).into_iter().flatten() {
        if agent.get("limited").and_then(Value::as_bool) == Some(true) {
            limited.push(json!({ "id": text_of(agent, "id"), "resetAt": text_of(agent, "limitResetAt") }));
        } else {
            usable.push(json!({ "id": text_of(agent, "id"), "provider": text_of(agent, "provider"), "state": text_of(agent, "state"), "model": text_of(agent, "defaultModel"), "turnsToday": text_of(agent, "turnsToday") }));
        }
    }
    json!({ "usable": usable, "limited": limited, "note": "agent_pick chooses one for you; detailed=true for every field" })
}

/// A list row keeps a short last reply and the first files; thread_read has everything.
pub(super) fn shrink_thread_row(row: &mut Value) {
    const REPLY_CHARS: usize = 400;
    const FILES_SHOWN: usize = 12;
    if let Some(reply) = row.get("lastReply").and_then(Value::as_str).filter(|reply| reply.chars().count() > REPLY_CHARS) {
        let short: String = reply.chars().take(REPLY_CHARS).collect();
        row["lastReply"] = json!(format!("{short}… (thread_read for the rest)"));
    }
    for key in ["filesTouched", "outsideOwnedFiles"] {
        if let Some(files) = row.get_mut(key).and_then(Value::as_array_mut).filter(|files| files.len() > FILES_SHOWN) {
            let total = files.len();
            files.truncate(FILES_SHOWN);
            files.push(json!(format!("… {total} files in all")));
        }
    }
}

/// Newest `limit` rows (default `default_limit`) of the array under `key`, with `total` and `hasMore`.
pub(super) fn capped_list(mut reply: Value, key: &str, arguments: &Value, default_limit: usize) -> Value {
    let limit = arguments.get("limit").and_then(Value::as_u64).map(|limit| limit as usize).unwrap_or(default_limit).max(1);
    if let Some(rows) = reply.get_mut(key).and_then(Value::as_array_mut) {
        let total = rows.len();
        rows.truncate(limit);
        rows.iter_mut().for_each(shrink_thread_row);
        reply["total"] = json!(total);
        reply["hasMore"] = json!(total > limit);
    }
    reply
}

/// A call without a thread id (the window, a terminal session) counts as yours; a thread counts when it has no parent.
pub(crate) async fn caller_is_parentless(hub: &HubHandle, caller_thread: Option<&str>) -> bool {
    let Some(thread_id) = caller_thread else { return true };
    // A warm spare lists its tools before any thread owns it, and is handed only to threads you
    // started yourself (`pool::sessions::hand_over_spare`). Refusing here left mirai-admin empty for good.
    if is_unclaimed_spare(thread_id) {
        return true;
    }
    match hub.call(HubCall::ReadThread { thread_id: thread_id.to_string() }).await {
        Ok(summary) => summary.get("error").is_none() && summary.get("parentThreadId").is_none() && summary.get("startedByTask").is_none(),
        Err(_) => false,
    }
}

/// A spare placeholder id (`spare-<n>`) that no thread has claimed yet (claimed ones resolve to the thread id).
fn is_unclaimed_spare(thread_id: &str) -> bool {
    thread_id.strip_prefix("spare-").is_some_and(|number| !number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit()))
}

/// Runs one tool by name for you (the window): no calling thread.
pub async fn run_tool(hub: &HubHandle, name: &str, arguments: &Value) -> Result<Value> {
    run_tool_as(hub, name, arguments, None).await
}

/// Runs one tool for the thread `caller_thread` (None = you, or a session without a thread id).
pub async fn run_tool_as(hub: &HubHandle, name: &str, arguments: &Value, caller_thread: Option<&str>) -> Result<Value> {
    let text_argument = |key: &str| arguments.get(key).and_then(Value::as_str).map(String::from);
    let text_or_empty = |key: &str| text_argument(key).unwrap_or_default();
    let thread_id = text_argument("thread_id");
    let folder = text_argument("folder");
    let missing = |what: &str| Ok(json!({ "error": format!("{what} is required") }));
    match name {
        "agents_list" => Ok(compact_agents(hub.call(HubCall::ListAgents).await?, arguments.get("detailed").and_then(Value::as_bool).unwrap_or(false))),
        "agent_pick" => hub.call(HubCall::PickAgent { provider: text_argument("provider") }).await,
        "agent_restart" => match text_argument("agent_id") {
            Some(agent_id) => hub.call(HubCall::RestartAgent { agent_id }).await,
            None => missing("agent_id"),
        },
        "agent_activate" | "agent_stop" => {
            let Some(agent_id) = text_argument("agent_id") else { return missing("agent_id") };
            let pool = hub.read().pool.clone();
            let Some(agent_index) = pool.index_of(&agent_id) else { return Ok(json!({ "error": format!("no agent '{agent_id}'") })) };
            if name == "agent_stop" {
                pool.stop(agent_index).await;
                return Ok(json!({ "agent": agent_id, "state": "stopped" }));
            }
            let started_at = std::time::Instant::now();
            Ok(match pool.activate(agent_index).await {
                Ok(()) => json!({ "agent": agent_id, "state": "ready", "tookMs": started_at.elapsed().as_millis() as u64 }),
                Err(error) => json!({ "agent": agent_id, "error": error.to_string() }),
            })
        }
        "usage" => hub.call(HubCall::Usage).await,
        "quota_refresh" => hub.call(HubCall::RefreshQuotas).await,
        "review_list" => hub.call(HubCall::ListReviews { caller_thread: caller_thread.map(String::from) }).await,
        "review_fix" => match (thread_id, text_argument("note")) {
            (Some(thread_id), Some(note)) => hub.call(HubCall::ReviewFix { thread_id, note, caller_thread: caller_thread.map(String::from) }).await,
            _ => missing("thread_id and note"),
        },
        "review_with_worker" => match thread_id {
            Some(thread_id) => hub.call(HubCall::ReviewWithWorker { thread_id, agent_id: text_argument("agent_id") }).await,
            None => missing("thread_id"),
        },
        "scorecard" => {
            let days = arguments.get("days").and_then(Value::as_u64).unwrap_or(30) as u32;
            hub.call(HubCall::Scorecard { days }).await
        }
        "task_start" => match start_task_call(arguments, caller_thread) {
            Some(call) => {
                if let Some(refused) = office_lock_check(hub, text_argument("cwd"), owns_of(arguments)).await {
                    return Ok(refused);
                }
                hub.call(call).await
            }
            None => missing("agent_id and prompt"),
        },
        "task_batch" => start_batch(hub, arguments, caller_thread).await,
        "task_chain" => {
            let steps: Vec<ChainStep> = arguments
                .get("steps")
                .and_then(Value::as_array)
                .map(|steps| {
                    steps
                        .iter()
                        .filter_map(|step| {
                            let text_of = |key: &str| step.get(key).and_then(Value::as_str).map(String::from).filter(|text| !text.is_empty());
                            Some(ChainStep {
                                agent_id: text_of("agent_id").unwrap_or_else(|| "auto".into()),
                                prompt: text_of("prompt")?,
                                template: text_of("template"),
                                owns: owns_of(step),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if steps.len() < 2 {
                return Ok(json!({ "error": "a chain needs 2 or more steps, each with a prompt" }));
            }
            let all_owned: Vec<String> = steps.iter().flat_map(|step| step.owns.clone()).collect();
            if let Some(refused) = office_lock_check(hub, text_argument("cwd"), all_owned).await {
                return Ok(refused);
            }
            hub.call(HubCall::StartChain { cwd: text_argument("cwd"), steps, parent_thread_id: caller_thread.map(String::from) }).await
        }
        "chain_list" => hub.call(HubCall::ListChains).await,
        "chain_cancel" => match text_argument("chain_id") {
            Some(chain_id) => hub.call(HubCall::CancelChain { chain_id }).await,
            None => missing("chain_id"),
        },
        "chain_resume" => match text_argument("chain_id") {
            Some(chain_id) => hub.call(HubCall::ResumeChain { chain_id }).await,
            None => missing("chain_id"),
        },
        "thread_new" => hub.call(HubCall::NewThread { agent_id: text_argument("agent_id").filter(|id| !id.is_empty()), cwd: text_argument("cwd") }).await,
        "threads_list" => hub.call(HubCall::ListThreads).await,
        "templates_list" => hub.call(HubCall::TemplatesList).await,
        "roadmap_propose" => super::roadmap::propose(hub, arguments, caller_thread).await,
        team_tool if super::team::NAMES.contains(&team_tool) => super::team::run(hub, team_tool, arguments, caller_thread).await,
        "thread_send" => match (thread_id, text_argument("prompt")) {
            (Some(thread_id), Some(prompt)) => hub.call(HubCall::SendMessage { thread_id, prompt }).await,
            _ => missing("thread_id and prompt"),
        },
        "thread_wait" => match thread_id {
            Some(thread_id) => {
                let seconds = arguments.get("timeout_seconds").and_then(Value::as_f64).unwrap_or(300.0);
                wait_for_thread(hub, thread_id, Duration::from_secs_f64(seconds.max(1.0)).min(WAIT_LIMIT)).await
            }
            None => missing("thread_id"),
        },
        "thread_read" | "thread_stop" | "thread_diff" | "thread_delete" | "thread_archive" | "thread_export" => {
            let Some(thread_id) = thread_id else { return missing("thread_id") };
            let is_review_read = name == "thread_read" || name == "thread_diff";
            let looked_at = is_review_read.then(|| thread_id.clone());
            let call = match name {
                "thread_read" => HubCall::ReadThread { thread_id },
                "thread_stop" => HubCall::StopThread { thread_id },
                "thread_diff" => HubCall::ThreadDiff { thread_id },
                "thread_delete" => HubCall::ThreadDelete { thread_id },
                "thread_archive" => HubCall::ThreadArchive { thread_id, archived: arguments.get("archived").and_then(Value::as_bool).unwrap_or(true) },
                _ => HubCall::ThreadExport { thread_id, folder },
            };
            let answer = hub.call(call).await;
            if let Some(thread_id) = looked_at {
                let _ = hub.call(HubCall::ReviewSeen { thread_id, reader_thread: caller_thread.map(String::from) }).await;
            }
            answer
        }
        "thread_rename" | "thread_move" | "thread_set_model" | "thread_set_effort" => {
            let key = match name {
                "thread_rename" => "title",
                "thread_move" => "agent_id",
                "thread_set_model" => "model",
                _ => "effort",
            };
            let (Some(thread_id), Some(value)) = (thread_id, text_argument(key)) else { return missing(&format!("thread_id and {key}")) };
            let call = match name {
                "thread_rename" => HubCall::ThreadRename { thread_id, title: value },
                "thread_move" => HubCall::ThreadMove { thread_id, agent_id: value },
                "thread_set_model" => HubCall::ThreadSetModel { thread_id, model: value },
                _ => HubCall::ThreadSetEffort { thread_id, effort: value },
            };
            hub.call(call).await
        }
        "projects_list" => hub.call(HubCall::Project(ProjectCall::List)).await,
        "project_pinned" => {
            let Some(folder) = folder else { return missing("folder") };
            match arguments.get("files").and_then(Value::as_array) {
                Some(files) => {
                    let files = files.iter().filter_map(Value::as_str).map(String::from).collect();
                    hub.call(HubCall::Project(ProjectCall::SetPinned { folder, files })).await
                }
                None => Ok(json!({ "folder": folder, "pinnedFiles": hub.read().pinned_files(&folder) })),
            }
        }
        "project_create" | "project_select" | "project_rename" | "project_archive" | "project_remove" => {
            let Some(folder) = folder else { return missing("folder") };
            let call = match name {
                "project_create" => ProjectCall::Create { folder },
                "project_select" => ProjectCall::Select { folder },
                "project_rename" => ProjectCall::Rename { folder, name: text_or_empty("name") },
                "project_archive" => ProjectCall::Archive { folder, archived: arguments.get("archived").and_then(Value::as_bool).unwrap_or(true) },
                _ => ProjectCall::Remove { folder },
            };
            hub.call(HubCall::Project(call)).await
        }
        "workspace" => {
            let call = ProjectCall::Workspace { action: text_or_empty("action"), name: text_or_empty("name"), new_name: text_or_empty("new_name"), folder: text_or_empty("folder") };
            hub.call(HubCall::Project(call)).await
        }
        "project_check_command" => {
            let Some(folder) = folder else { return missing("folder") };
            match text_argument("command") {
                Some(command) => hub.call(HubCall::Project(ProjectCall::SetCheckCommand { folder, command })).await,
                None => Ok(json!({ "folder": folder, "checks": hub::project_checks_json(&folder) })),
            }
        }
        "settings_get" => Ok(settings_get(hub).await),
        "settings_set" => settings_set(hub, arguments).await,
        "mcp_servers_list" => Ok(mcp_servers_list()),
        "mcp_server_toggle" => {
            let (Some(server_name), Some(on)) = (text_argument("name"), arguments.get("on").and_then(Value::as_bool)) else { return missing("name and on") };
            agent::mcp_router::ensure_config_file();
            agent::mcp_router::set_disabled(&server_name, !on)?;
            Ok(json!({ "name": server_name, "on": on, "note": "new worker sessions pick this up" }))
        }
        _ if name.starts_with("brain_") => Ok(match crate::brain_tools::run(hub, name, arguments, caller_thread).await {
            Ok(text) => Value::String(text),
            Err(error) => json!({ "error": error }),
        }),
        "rules_get" => crate::memory_tools::run(hub, name, arguments).await,
        "full_output" => Ok(crate::context_tools::run_full_output(arguments)),
        "repo_map" => Ok(crate::context_tools::run_repo_map(hub, arguments, caller_thread).await),
        "lesson_add" | "lessons_list" => Ok(crate::context_tools::run_lesson(hub, name, arguments, caller_thread).await),
        "todo_list" | "todo_add" | "todo_update" => Ok(crate::todo_tools::run(name, arguments)),
        "rules_set" => {
            if !caller_is_parentless(hub, caller_thread).await {
                return Ok(json!({ "error": "only a thread the user started may change rules. Ask the user or the thread that started you." }));
            }
            crate::memory_tools::run(hub, name, arguments).await
        }
        "project_mcp_get" => {
            let Some(folder) = text_argument("folder") else { return missing("folder") };
            let assigned = agent::project_mcp::assigned(&folder);
            let effective: Vec<String> = agent::project_mcp::servers_for(&folder).into_iter().map(|entry| entry.name).collect();
            Ok(json!({ "folder": folder, "assigned": assigned, "effective": effective }))
        }
        "project_mcp_set" => {
            let Some(folder) = text_argument("folder") else { return missing("folder") };
            let names: Vec<String> = arguments
                .get("names")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let library: std::collections::HashSet<String> = agent::mcp_router::load().into_iter().map(|entry| entry.name).collect();
            let unknown: Vec<&str> = names.iter().filter(|name| !library.contains(*name)).map(String::as_str).collect();
            if !unknown.is_empty() {
                return Ok(json!({ "error": format!("unknown library servers: {}. Use mcp_servers_list to see valid names.", unknown.join(", ")) }));
            }
            agent::project_mcp::set_assigned(&folder, &names)?;
            Ok(json!({ "folder": folder, "names": names }))
        }
        "kaggle_status" => Ok(tokio::task::spawn_blocking(agent::kaggle::status).await??.to_json()),
        "kaggle_switch" => kaggle_switch(hub, arguments).await,
        "api_keys_list" => {
            let entries = tokio::task::spawn_blocking(agent::api_keys::list).await??;
            let rows: Vec<Value> = entries
                .iter()
                .map(|entry| json!({ "providerId": entry.provider_id, "baseUrl": entry.base_url, "key": entry.key_hint, "models": entry.model_count, "account": entry.account, "title": agent::api_keys::provider_title(&entry.provider_id) }))
                .collect();
            Ok(json!({ "keys": rows }))
        }
        "api_keys_add" => api_keys_add(hub, arguments).await,
        "api_keys_remove" => {
            let Some(provider_id) = text_argument("provider_id") else { return missing("provider_id") };
            match tokio::task::spawn_blocking(move || agent::api_keys::remove(&provider_id)).await? {
                Ok(()) => Ok(json!({ "removed": true, "restarted": hub.call(HubCall::RestartOpencode).await.unwrap_or_default()["restarted"] })),
                Err(error) => Ok(json!({ "error": error.to_string() })),
            }
        }
        "api_keys_test" => {
            let Some(provider_id) = text_argument("provider_id") else { return missing("provider_id") };
            match tokio::task::spawn_blocking(move || agent::api_keys::test(&provider_id)).await? {
                Ok(seconds) => Ok(json!({ "ok": true, "seconds": (seconds * 10.0).round() / 10.0 })),
                Err(error) => Ok(json!({ "ok": false, "error": error.to_string() })),
            }
        }
        "api_keys_usage" => {
            let Some(provider_id) = text_argument("provider_id") else { return missing("provider_id") };
            match tokio::task::spawn_blocking(move || agent::api_keys::daily_usage(&provider_id)).await? {
                Ok(Some(usage)) => Ok(json!({ "used": usage.used.round(), "limit": usage.limit, "unit": usage.unit, "resetsInMinutes": agent::api_keys::minutes_to_daily_reset() })),
                Ok(None) => Ok(json!({ "none": true })),
                Err(error) => Ok(json!({ "error": error.to_string() })),
            }
        }
        "office_upload_list" => {
            let Some(folder) = text_argument("folder") else { return missing("folder") };
            let Some(connection) = office::connection_for(&folder) else { return Ok(json!({ "error": format!("no office connection for {folder}") })) };
            let touched = hub::touched_by_thread(&hub.read().threads);
            let groups = tokio::task::spawn_blocking(move || hub::upload_groups(&touched, &connection.local_root)).await?;
            Ok(json!({ "groups": office::upload_list::groups_json(&groups) }))
        }
        "browser_cdp" if !caller_is_parentless(hub, caller_thread).await => Ok(json!({ "error": "only a thread the user started may call browser_cdp" })),
        browser_tool if crate::browser::is_browser_tool(browser_tool) => crate::browser::run(browser_tool, arguments, caller_thread).await,
        office_tool if crate::office_tools::is_office_tool(office_tool) =>crate::office_tools::run(office_tool, arguments).await,
        other => Ok(json!({ "error": format!("unknown tool {other}") })),
    }
}
