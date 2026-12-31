//! Tasks from VS Code extensions (Maven, npm, MuleSoft and other `tasks.registerTaskProvider` tasks): they join the
//! project's tasks.json tasks in the task picker and run the same way, and an extension's own `tasks.fetchTasks`,
//! `executeTask` and `terminate` are answered here.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ext_host_ui::{ExtHost, ExtHostEvent};
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use serde_json::Value;
use vscode_tasks::configuration::Task as TaskConfig;

use crate::MiraiWindow;

/// The tasks extensions provided at the last ask, for the picker (it reads them without waiting).
static PROVIDED: Mutex<Vec<TaskConfig>> = Mutex::new(Vec::new());
/// How many task providers were registered at the last ask, so a new provider asks again.
static PROVIDERS_SEEN: Mutex<usize> = Mutex::new(0);

/// The tasks extensions provided at the last ask.
pub(crate) fn provided() -> Vec<TaskConfig> {
    PROVIDED.lock().unwrap().clone()
}

/// `ITaskDTO`s as tasks of `folder`; ones Mirai can't read are left out.
fn to_tasks(dtos: &[Value], folder: &Path) -> Vec<TaskConfig> {
    let mut tasks: Vec<TaskConfig> = Vec::new();
    for dto in dtos {
        let Some(task) = TaskConfig::from_dto(dto, None, Some(folder)) else { continue };
        if !tasks.iter().any(|known| known.label == task.label) {
            tasks.push(task);
        }
    }
    tasks
}

/// A tasks.json entry that only configures a provided task (`{ "type": "npm", "script": "build", ... }`) laid over
/// the task it configures; any other task as it is.
pub(crate) fn resolved(task: &TaskConfig, provided: &[TaskConfig]) -> TaskConfig {
    if !task.configures {
        return task.clone();
    }
    provided.iter().find(|candidate| task.configures_task(candidate)).map_or_else(|| task.clone(), |candidate| candidate.customize(task))
}

/// The task an extension's `executeTask` names: its DTO, or a handle (`{ id }`) of a task Mirai listed.
fn task_for(value: &Value, folder: &Path) -> Option<TaskConfig> {
    if value.get("execution").is_some_and(|execution| !execution.is_null()) {
        return TaskConfig::from_dto(value, None, Some(folder));
    }
    let id = value["id"].as_str().or(value["_id"].as_str())?;
    let (configured, _) = vscode_tasks::run::load_tasks(folder);
    let provided = provided();
    configured.iter().chain(provided.iter()).find(|task| task.id == id).map(|task| resolved(task, &provided))
}

impl MiraiWindow {
    /// Asks the extensions for their tasks again; the picker lists them once they come.
    pub(crate) fn refresh_extension_tasks(&mut self, cx: &mut Context<Self>) {
        let job = self.ext_host.read(cx).provided_tasks_job();
        let folder = PathBuf::from(&self.project_root);
        cx.spawn(async move |_, cx| {
            let tasks = cx.background_executor().spawn(async move { to_tasks(&job(), &folder) }).await;
            *PROVIDED.lock().unwrap() = tasks;
        })
        .detach();
    }

    /// Asks again when an extension registered or dropped a task provider.
    pub(crate) fn refresh_extension_tasks_if_new(&mut self, cx: &mut Context<Self>) {
        let count = self.ext_host.read(cx).task_provider_count();
        let changed = {
            let mut seen = PROVIDERS_SEEN.lock().unwrap();
            let changed = *seen != count;
            *seen = count;
            changed
        };
        if changed && count > 0 {
            self.refresh_extension_tasks(cx);
        }
    }

    /// Handles the task events of `host`; false for any other event.
    pub(crate) fn on_ext_task_event(&mut self, host: &Entity<ExtHost>, event: &ExtHostEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let folder = PathBuf::from(&self.project_root);
        match event {
            ExtHostEvent::FetchTasks { req, kind } => {
                let (req, kind) = (*req, kind.clone());
                let job = host.read(cx).provided_tasks_job();
                let host = host.clone();
                cx.spawn(async move |_, cx| {
                    let dtos = cx
                        .background_executor()
                        .spawn(async move {
                            let provided = to_tasks(&job(), &folder);
                            let (configured, _) = vscode_tasks::run::load_tasks(&folder);
                            let mut tasks: Vec<TaskConfig> = configured.iter().map(|task| resolved(task, &provided)).filter(|task| task.execution.is_some()).collect();
                            tasks.extend(provided.into_iter().filter(|task| !configured.iter().any(|known| known.configures_task(task))));
                            tasks.into_iter().map(|task| task.to_dto()).filter(|dto| kind.as_deref().is_none_or(|kind| dto["definition"]["type"] == kind)).collect::<Vec<_>>()
                        })
                        .await;
                    let _ = host.update(cx, |host, _| host.answer(req, Value::Array(dtos)));
                })
                .detach();
            }
            ExtHostEvent::RunTask { req, task } => match task_for(task, &folder) {
                Some(config) => {
                    let execution = ext_host_ui::tasks::execution_dto(&config.to_dto());
                    host.read(cx).answer(*req, execution);
                    let label = config.label.clone();
                    self.run_task_plan(label, vec![config], window, cx);
                }
                None => host.read(cx).answer_error(*req, "Task not found"),
            },
            ExtHostEvent::StopTask { req, .. } => {
                // Mirai runs one task at a time: stopping means stopping that one.
                self.stop_task(cx);
                host.read(cx).answer(*req, Value::Null);
            }
            _ => return false,
        }
        true
    }

    /// The host hears that `task` started or ended, for extensions that wait on `tasks.onDidEndTask`.
    pub(crate) fn report_task_started(&self, task: &TaskConfig, process_id: u32, cx: &App) {
        self.ext_host.read(cx).report_task_started(&task.to_dto(), Some(process_id));
    }

    pub(crate) fn report_task_ended(&self, task: &TaskConfig, exit_code: Option<i32>, cx: &App) {
        self.ext_host.read(cx).report_task_ended(&task.to_dto(), exit_code);
    }

    /// A task that can't run here: the user hears why.
    pub(crate) fn explain_unrunnable_task(&self, task: &TaskConfig, window: &mut Window, cx: &mut App) {
        let custom = task.execution.as_ref().is_some_and(|execution| execution["customExecution"] == "customExecution");
        let message = if custom {
            format!("\"{}\" runs inside its extension's own terminal, which Mirai can't show yet", task.label)
        } else {
            format!("\"{}\" has no command to run", task.label)
        };
        window.push_notification(message, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn provided_task(script: &str) -> Value {
        json!({
            "_id": "", "name": script, "source": { "label": "npm", "extensionId": "pub.npm" },
            "definition": { "type": "npm", "script": script },
            "execution": { "commandLine": format!("npm run {script}") },
            "problemMatchers": [], "hasDefinedMatchers": false,
        })
    }

    #[::core::prelude::v1::test]
    fn provided_tasks_are_labelled_by_source_once() {
        let tasks = to_tasks(&[provided_task("build"), provided_task("build"), json!({ "name": "broken" })], Path::new("/p"));
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].label, "npm: build");
        assert_eq!(tasks[0].workspace_folder.as_deref(), Some(Path::new("/p")));
    }

    #[::core::prelude::v1::test]
    fn handles_find_provided_tasks_by_id() {
        let tasks = to_tasks(&[provided_task("lint")], Path::new("/p"));
        let id = tasks[0].id.clone();
        *PROVIDED.lock().unwrap() = tasks;
        let found = task_for(&json!({ "id": id, "workspaceFolder": "/p" }), Path::new("/p"));
        assert_eq!(found.map(|task| task.label), Some("npm: lint".to_owned()));
        assert!(task_for(&json!({ "id": "nothing" }), Path::new("/p")).is_none());
    }
}
