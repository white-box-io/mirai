use super::*;

impl Hub {
    pub(super) fn on_project_call(&mut self, call: ProjectCall) -> Value {
        match call {
            ProjectCall::List => self.project_list(),
            ProjectCall::Create { folder } => {
                let folder = windows_folder(&folder);
                let path = std::path::Path::new(&folder);
                if !path.is_absolute() {
                    return error("folder must be an absolute path");
                }
                if !path.is_dir() {
                    if !path.parent().is_some_and(std::path::Path::is_dir) {
                        return error("parent folder does not exist");
                    }
                    if let Err(create_error) = std::fs::create_dir(path) {
                        return error(format!("could not create folder: {create_error}"));
                    }
                }
                self.add_own_project(&folder);
                if !self.workspace.is_empty() && self.workspace_of(&folder).is_none() {
                    self.set_project_workspace(&folder, Some(&self.workspace.clone()));
                }
                self.save_preferences();
                json!({ "folder": folder, "added": true })
            }
            ProjectCall::Select { folder } => {
                let folder = windows_folder(&folder);
                match self.use_folder(&folder) {
                    Ok(()) => json!({ "folder": folder, "selected": true, "note": "new threads open here" }),
                    Err(message) => error(message),
                }
            }
            ProjectCall::Rename { folder, name } => {
                let folder = windows_folder(&folder);
                self.rename_project(&folder, &name);
                json!({ "folder": folder, "name": name.trim() })
            }
            ProjectCall::Archive { folder, archived } => {
                let folder = windows_folder(&folder);
                self.set_project_archived(&folder, archived);
                json!({ "folder": folder, "archived": archived })
            }
            ProjectCall::Remove { folder } => {
                let folder = windows_folder(&folder);
                match self.remove_project(&folder) {
                    Ok(()) => json!({ "folder": folder, "removed": true, "workingFolder": self.working_folder, "note": "folder on disk and its threads are kept" }),
                    Err(message) => error(message),
                }
            }
            ProjectCall::ToggleFolded { folder } => {
                self.toggle_folded(&folder);
                json!({ "folder": folder, "folded": self.is_folded(&folder) })
            }
            ProjectCall::SetRules { folder, rules } => {
                let folder = windows_folder(&folder);
                self.set_project_rules(&folder, &rules);
                json!({ "folder": folder, "hasWorkerRules": !rules.trim().is_empty() })
            }
            ProjectCall::SetPinned { folder, files } => {
                let folder = windows_folder(&folder);
                let files: Vec<String> = files.iter().map(|file| file.trim().replace('/', "\\")).filter(|file| !file.is_empty()).collect();
                self.set_pinned_files(&folder, files.clone());
                json!({ "folder": folder, "pinnedFiles": files })
            }
            ProjectCall::SetCheckCommand { folder, command } => {
                let folder = windows_folder(&folder);
                match crate::project_checks::set_single_check(&folder, &command) {
                    Ok(()) => json!({ "folder": folder, "checks": crate::project_checks::checks_json(&folder) }),
                    Err(problem) => error(&problem),
                }
            }
            ProjectCall::Workspace { action, name, new_name, folder } => {
                let folder = if folder.is_empty() { folder } else { windows_folder(&folder) };
                let done = match action.as_str() {
                    "create" => self.create_workspace(&name),
                    "rename" => self.rename_workspace(&name, &new_name),
                    "remove" => self.remove_workspace(&name),
                    "show" => self.show_workspace(if name == "all" { "" } else { &name }),
                    "assign" if folder.is_empty() => Err("folder is required".into()),
                    "assign" if !name.is_empty() && !self.workspaces.contains(&name) => Err(format!("no workspace {name}")),
                    "assign" => {
                        self.set_project_workspace(&folder, Some(name.as_str()).filter(|name| !name.is_empty()));
                        Ok(())
                    }
                    other => Err(format!("unknown workspace action {other}")),
                };
                match done {
                    Ok(()) => json!({ "ok": true, "workspaces": self.workspaces, "shownWorkspace": if self.workspace.is_empty() { "all" } else { &self.workspace } }),
                    Err(message) => error(message),
                }
            }
        }
    }

    pub fn thread_summary(&self, thread: &Thread, with_reply: bool) -> Value {
        let model_id = thread.model.clone().or_else(|| thread.wanted_model.clone());
        let model_name = model_id.as_ref().and_then(|id| {
            thread.models.iter().find(|(model_id, _)| model_id == id).map(|(_, name)| name.clone())
        });
        
        let mut summary = json!({
            "threadId": thread.id,
            "title": thread.title,
            "agent": self.pool.agent(thread.agent_index).spec.id,
            "cwd": thread.cwd,
            "model": model_id,
            "modelName": model_name,
            "state": match (thread.state, thread.queued_prompt.is_some()) {
                (_, true) | (ThreadState::Running, _) => "running",
                (ThreadState::Failed, _) => "failed",
                (ThreadState::Idle, _) => "idle",
            },
            "turns": thread.turns,
            "toolCalls": thread.tool_calls,
            "filesTouched": thread.files_touched.iter().collect::<Vec<_>>(),
            "lastTurnSeconds": thread.last_turn.map(|duration| duration.as_secs_f32()),
            "review": thread.review,
        });
        if let Some(parent_thread_id) = &thread.parent_thread_id {
            summary["parentThreadId"] = json!(parent_thread_id);
        }
        if thread.started_by_task {
            summary["startedByTask"] = json!(true);
        }
        if let Some(plan_mode) = crate::plan_mode::plan_mode_json(thread) {
            summary["planMode"] = plan_mode;
        }
        let fallbacks: Vec<&String> = thread
            .items
            .iter()
            .filter_map(|item| match item {
                ChatItem::Note(note) if note.starts_with("limit hit") => Some(note),
                _ => None,
            })
            .collect();
        if !fallbacks.is_empty() {
            summary["fallbacks"] = json!(fallbacks);
        }
        if thread.archived {
            summary["archived"] = Value::Bool(true);
        }
        if thread.checks_pending {
            summary["checksPending"] = Value::Bool(true);
        }
        if thread.state == ThreadState::Running && thread.stall_warned {
            summary["stalledSeconds"] = json!(thread.last_activity.elapsed().as_secs());
        }
        if with_reply {
            let last_reply = output_trim::trim_for_reader(&thread.last_reply(), 6000);
            summary["lastReply"] = Value::String(last_reply);
            summary["error"] = thread.last_error().map(Value::String).unwrap_or(Value::Null);
            if !thread.owned_files.is_empty() {
                let touched: Vec<String> = thread.files_touched.iter().cloned().collect();
                summary["outsideOwnedFiles"] = json!(orchestration::files_outside_owned(&touched, &thread.owned_files, &thread.cwd));
            }
            if !thread.checks.is_empty() {
                let trimmed_checks: Vec<Value> = thread.checks.iter().map(|check| {
                    let trimmed_output = output_trim::trim_for_reader(&check.output, 3000);
                    json!({ "name": check.name, "ok": check.ok, "output": trimmed_output })
                }).collect();
                summary["checks"] = json!(trimmed_checks);
            }
        }
        summary
    }
}
