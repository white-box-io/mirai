//! `MainThreadTask`: task providers extensions register (`tasks.registerTaskProvider`, such as npm or Maven tasks)
//! are kept here; `tasks.fetchTasks`, `tasks.executeTask` and `terminate` go to the window, which runs tasks.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use super::{json_arg, str_arg, u32_arg};
use crate::main_thread::Handled;
use crate::rpc::{Arg, Reply};
use crate::session::Session;

/// `$registerSupportedExecutions(custom, shell, process)`.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedExecutions {
    pub custom: bool,
    pub shell: bool,
    pub process: bool,
}

static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);

impl Session {
    pub(super) fn handle_task(&mut self, req: u32, method: &str, args: &[Arg]) -> Option<Handled> {
        let empty = Some(Handled::Reply(Reply::Empty));
        match method {
            // Tasks run on this machine; the host's own system info is all the workbench needs.
            "$registerTaskSystem" | "$customExecutionComplete" => empty,
            "$registerSupportedExecutions" => {
                let flag = |index: usize| json_arg(args, index) == true;
                let executions = SupportedExecutions { custom: flag(0), shell: flag(1), process: flag(2) };
                self.change_services(|services| services.task_executions = executions);
                empty
            }
            "$registerTaskProvider" => {
                let (handle, kind) = (u32_arg(args, 0), str_arg(args, 1));
                self.change_services(|services| drop(services.task_providers.insert(handle, kind)));
                empty
            }
            "$unregisterTaskProvider" => {
                let handle = u32_arg(args, 0);
                self.change_services(|services| drop(services.task_providers.remove(&handle)));
                empty
            }
            "$createTaskId" => Some(Handled::Reply(Reply::Json(json!(task_id(&json_arg(args, 0)))))),
            "$fetchTasks" | "$getTaskExecution" | "$executeTask" | "$terminateTask" => Some(self.forward_to_ui(req, "MainThreadTask", method, args)),
            _ => None,
        }
    }
}

/// The task's own `_id`, else a new one.
pub fn task_id(task: &Value) -> String {
    match task["_id"].as_str().filter(|id| !id.is_empty()) {
        Some(id) => id.to_owned(),
        None => format!("mirai-extension-task-{}", NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_keep_their_id_or_get_one() {
        assert_eq!(task_id(&json!({ "_id": "npm.build" })), "npm.build");
        let made = task_id(&json!({ "name": "x" }));
        assert!(made.starts_with("mirai-extension-task-"));
        assert_ne!(made, task_id(&json!({ "_id": "" })));
    }
}
