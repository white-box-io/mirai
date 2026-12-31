//! Tasks and extensions: the tasks extensions provide (`tasks.registerTaskProvider`) join the project's own in the
//! task picker, and an extension's `tasks.fetchTasks`, `executeTask` and `terminate` go to the workspace, which
//! runs tasks. The host hears when a task starts and ends, as extensions wait on `onDidEndTask`.

use std::time::Duration;

use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::rpc::Reply;
use vscode_exthost::session::CallResult;

use crate::{ExtHost, ExtHostEvent};

/// Activating a task extension can take a while (a language server starting).
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(15);
/// One provider's `provideTasks` (npm reads every package.json).
const PROVIDE_TIMEOUT: Duration = Duration::from_secs(30);

impl ExtHost {
    pub(crate) fn handle_task_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        match request.method.as_str() {
            "$fetchTasks" => {
                let kind = request.json(0)["type"].as_str().map(str::to_owned);
                cx.emit(ExtHostEvent::FetchTasks { req: request.req, kind });
            }
            "$executeTask" => cx.emit(ExtHostEvent::RunTask { req: request.req, task: request.json(0) }),
            "$terminateTask" => cx.emit(ExtHostEvent::StopTask { req: request.req, id: request.str(0) }),
            "$getTaskExecution" => self.reply(request.req, execution_dto(&request.json(0))),
            _ => self.reply(request.req, Value::Null),
        }
    }

    /// Answers a host request the workspace took on from an event (`FetchTasks`, `RunTask`, `StopTask`).
    pub fn answer(&self, req: Option<u32>, value: Value) {
        self.reply(req, value);
    }

    /// Fails a host request the workspace took on.
    pub fn answer_error(&self, req: Option<u32>, message: &str) {
        self.reply_error(req, message);
    }

    /// How many task providers extensions registered.
    pub fn task_provider_count(&self) -> usize {
        self.link().map_or(0, |linked| linked.shared.lock().unwrap().services.task_providers.len())
    }

    /// A job that asks every task provider for its tasks (`ITaskDTO`s); run it off the UI thread. Extensions that
    /// provide task types are activated first, as VS Code does when the task picker opens.
    pub fn provided_tasks_job(&self) -> impl FnOnce() -> Vec<Value> + Send + 'static {
        let linked = self.link();
        let task_types: Vec<String> = self
            .extensions
            .iter()
            .flat_map(|extension| extension.description["contributes"]["taskDefinitions"].as_array().cloned().unwrap_or_default())
            .filter_map(|definition| definition["type"].as_str().map(str::to_owned))
            .collect();
        move || {
            let Some(linked) = linked else { return Vec::new() };
            let mut events = vec!["onCommand:workbench.action.tasks.runTask".to_owned()];
            events.extend(task_types.iter().map(|kind| format!("onTaskType:{kind}")));
            for event in events {
                call(&linked, "ExtHostExtensionService", "$activateByEvent", json!([event, 0]), ACTIVATION_TIMEOUT);
            }
            let providers: Vec<(u32, String)> = linked.shared.lock().unwrap().services.task_providers.iter().map(|(handle, kind)| (*handle, kind.clone())).collect();
            let mut valid: serde_json::Map<String, Value> = ["shell", "process"].iter().map(|kind| (kind.to_string(), json!(true))).collect();
            valid.extend(task_types.iter().chain(providers.iter().map(|(_, kind)| kind)).map(|kind| (kind.clone(), json!(true))));
            let mut tasks = Vec::new();
            for (handle, _) in providers {
                let Some(set) = call(&linked, "ExtHostTask", "$provideTasks", json!([handle, valid]), PROVIDE_TIMEOUT) else { continue };
                tasks.extend(set["tasks"].as_array().cloned().unwrap_or_default());
            }
            tasks
        }
    }

    /// The host hears that a task started (`tasks.onDidStartTask`, `onDidStartTaskProcess`).
    pub fn report_task_started(&self, task: &Value, process_id: Option<u32>) {
        let execution = execution_dto(task);
        let definition = task["definition"].clone();
        self.send("ExtHostTask", "$onDidStartTask", vec![execution.clone(), json!(0), definition]);
        if let Some(process_id) = process_id {
            self.send("ExtHostTask", "$onDidStartTaskProcess", vec![json!({ "id": execution["id"], "processId": process_id })]);
        }
    }

    /// The host hears that a task ended (`onDidEndTaskProcess`, `onDidEndTask`).
    pub fn report_task_ended(&self, task: &Value, exit_code: Option<i32>) {
        let execution = execution_dto(task);
        self.send("ExtHostTask", "$onDidEndTaskProcess", vec![json!({ "id": execution["id"], "exitCode": exit_code })]);
        self.send("ExtHostTask", "$OnDidEndTask", vec![execution]);
    }
}

/// `ITaskExecutionDTO` for a task DTO or a task handle (`{ id, workspaceFolder }`).
pub fn execution_dto(task: &Value) -> Value {
    let id = task["_id"].as_str().or(task["id"].as_str()).unwrap_or_default();
    let dto = if task.get("execution").is_some() || task.get("definition").is_some() { task.clone() } else { Value::Null };
    json!({ "id": id, "task": dto })
}

/// A call to the host that waits for its answer; `None` when it failed or timed out.
fn call(linked: &vscode_exthost::app_host::Linked, proxy: &'static str, method: &'static str, args: Value, timeout: Duration) -> Option<Value> {
    let bytes = serde_json::to_vec(&args).ok()?;
    let (_, answer) = linked.handle.call(proxy, method, bytes, timeout);
    match answer.recv().ok()? {
        CallResult::Ok(Reply::Json(value)) => Some(value),
        CallResult::Ok(_) => Some(Value::Null),
        CallResult::Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executions_name_the_task() {
        let dto = json!({ "_id": "npm.build", "definition": { "type": "npm" }, "execution": { "commandLine": "npm run build" } });
        assert_eq!(execution_dto(&dto), json!({ "id": "npm.build", "task": dto }));
        assert_eq!(execution_dto(&json!({ "id": "x", "workspaceFolder": "/p" })), json!({ "id": "x", "task": null }));
    }
}
