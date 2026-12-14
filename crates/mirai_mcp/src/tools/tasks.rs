use super::*;

pub(super) fn owns_of(arguments: &Value) -> Vec<String> {
    arguments.get("owns").and_then(Value::as_array).map(|entries| entries.iter().filter_map(|entry| entry.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Office lock (read-only SSH md5 check). Some(refusal) when the task must not start.
pub(super) async fn office_lock_check(hub: &HubHandle, cwd: Option<String>, owns: Vec<String>) -> Option<Value> {
    let cwd = cwd.map(|folder| hub::windows_folder(&folder)).unwrap_or_else(|| hub.read().working_folder.clone());
    let checked = tokio::task::spawn_blocking(move || office::lock::check_before_task(&cwd, &owns)).await;
    match checked {
        Ok(Ok(())) => None,
        Ok(Err(problem)) => Some(json!({ "error": problem })),
        Err(join_error) => Some(json!({ "error": format!("office lock check crashed: {join_error}") })),
    }
}

pub(super) fn start_task_call(arguments: &Value, caller_thread: Option<&str>) -> Option<HubCall> {
    let text_of = |key: &str| arguments.get(key).and_then(Value::as_str).map(String::from);
    let owns = owns_of(arguments);
    Some(HubCall::StartTask {
        agent_id: text_of("agent_id")?,
        prompt: text_of("prompt")?,
        cwd: text_of("cwd"),
        model: text_of("model"),
        owns,
        template: text_of("template"),
        parent_thread_id: caller_thread.map(String::from),
    })
}

pub(super) async fn start_batch(hub: &HubHandle, arguments: &Value, caller_thread: Option<&str>) -> Result<Value> {
    let tasks = arguments.get("tasks").and_then(Value::as_array).cloned().unwrap_or_default();
    if tasks.is_empty() {
        return Ok(json!({ "error": "tasks is empty" }));
    }
    let mut started = Vec::new();
    for task in &tasks {
        let cwd = task.get("cwd").and_then(Value::as_str).map(String::from);
        started.push(match start_task_call(task, caller_thread) {
            Some(call) => match office_lock_check(hub, cwd, owns_of(task)).await {
                Some(refused) => refused,
                None => hub.call(call).await.unwrap_or_else(|error| json!({ "error": error.to_string() })),
            },
            None => json!({ "error": "agent_id and prompt are required" }),
        });
    }
    if arguments.get("wait").and_then(Value::as_bool) != Some(true) {
        return Ok(json!({ "tasks": started }));
    }
    let seconds = arguments.get("timeout_seconds").and_then(Value::as_f64).unwrap_or(300.0);
    let limit = Duration::from_secs_f64(seconds.max(1.0)).min(WAIT_LIMIT);
    let waits = started.iter().map(|task| {
        let thread_id = task.get("threadId").and_then(Value::as_str).map(String::from);
        let task = task.clone();
        async move {
            match thread_id {
                Some(thread_id) => wait_for_thread(hub, thread_id, limit).await.unwrap_or_else(|error| json!({ "error": error.to_string() })),
                None => task,
            }
        }
    });
    Ok(json!({ "tasks": futures::future::join_all(waits).await }))
}

pub async fn wait_for_thread(hub: &HubHandle, thread_id: String, limit: Duration) -> Result<Value> {
    let started = Instant::now();
    loop {
        let summary = hub.call(HubCall::ReadThread { thread_id: thread_id.clone() }).await?;
        let running = summary.get("state").and_then(Value::as_str) == Some("running") || summary.get("checksPending").and_then(Value::as_bool) == Some(true);
        if !running || started.elapsed() >= limit {
            let mut summary = summary;
            summary["timedOut"] = json!(running);
            return Ok(summary);
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}
