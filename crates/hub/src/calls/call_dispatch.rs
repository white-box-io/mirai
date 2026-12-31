use super::*;
use crate::thread_groups;

fn group_belongs_to_project(group_project: &str, thread_project: &str) -> bool {
    projects::same_folder(group_project, thread_project)
}

#[cfg(test)]
mod tests {
    use super::group_belongs_to_project;

    #[test]
    fn group_project_matches_thread_folder() {
        assert!(group_belongs_to_project("C:\\Work\\Project", "c:/work/project/"));
        assert!(!group_belongs_to_project("C:\\Work\\Project", "C:\\Work\\Other"));
    }
}

impl Hub {
    pub fn call(&mut self, call: HubCall) -> Value {
        match call {
            HubCall::RunProjectChecks { project } => {
                if self.start_project_check_run(&project) { json!({ "started": true }) } else { json!({ "running": true }) }
            }
            HubCall::ProjectProblems { project } => {
                let (problems, running) = self.project_problems(&project);
                json!({ "problems": problems, "running": running })
            }
            HubCall::ListAgents => json!({ "agents": self.agent_rows() }),
            HubCall::ListThreads => {
                let threads: Vec<Value> = self.threads.iter().rev().map(|thread| self.thread_summary(thread, false)).collect();
                json!({ "threads": threads })
            }
            HubCall::StartTask { agent_id, prompt, cwd, model, owns, template, parent_thread_id } => self.start_task(agent_id, prompt, cwd, model, owns, template, parent_thread_id),
            HubCall::NewThread { agent_id, cwd } => {
                let agent_index = match agent_id {
                    Some(agent_id) => match self.agent_by_id_or_pick(&agent_id) {
                        Some(agent_index) => agent_index,
                        None => return error(format!("no free agent for '{agent_id}'")),
                    },
                    None => self.default_agent,
                };
                if agent_index >= self.pool.agent_count() {
                    return error("no agents yet: add an account in Settings → Accounts");
                }
                let cwd = cwd.map(|folder| windows_folder(&folder)).unwrap_or_else(|| self.working_folder.clone());
                let thread_index = self.new_thread_in(agent_index, cwd);
                json!({ "threadId": self.threads[thread_index].id, "agent": self.pool.agent(agent_index).spec.id })
            }
            HubCall::ThreadFromFile { project_folder, agent_index, title, file_path } => {
                let agent_count = self.pool.agent_count();
                if agent_count == 0 {
                    return error("no agents yet: add an account in Settings → Accounts");
                }
                let default_index = if self.default_agent < agent_count { self.default_agent } else { 0 };
                let agent_index = agent_index.filter(|&index| index < agent_count).unwrap_or(default_index);
                let thread_index = self.new_thread_from_file(windows_folder(&project_folder), agent_index, title, file_path);
                json!({ "threadId": self.threads[thread_index].id })
            }
            HubCall::StoredSessions { .. } |HubCall::ListMcpTools { .. } | HubCall::OneShot { .. } =>error("answered by the hub loop"),
            HubCall::OpenStoredSession { agent_id, cwd, session_id, title } => {
                let Some(agent_index) = self.pool.index_of(&agent_id) else { return error(format!("no agent '{agent_id}'")) };
                // Already open in a chat: go back to it instead of loading the session twice.
                if let Some(thread) = self.threads.iter().find(|thread| thread.session_id.as_deref() == Some(session_id.as_str()) || thread.load_session_id.as_deref() == Some(session_id.as_str())) {
                    return json!({ "threadId": thread.id });
                }
                let thread_index = self.reopen_stored_session(agent_index, windows_folder(&cwd), session_id, title);
                json!({ "threadId": self.threads[thread_index].id })
            }
            HubCall::SendMessage { thread_id, prompt } => self.send_message(thread_id, prompt),
            HubCall::ReviewNoteAdd { thread_id, note } => self.review_note_add(thread_id, note),
            HubCall::ReviewNoteRemove { thread_id, note_id } => self.review_note_remove(thread_id, note_id),
            HubCall::ReviewNotesClear { thread_id } => self.review_notes_clear(thread_id),
            HubCall::ThreadSendReview { thread_id } => self.thread_send_review(thread_id),
            HubCall::ThreadSetPr { thread_id, pr } => self.thread_set_pr(thread_id, pr),
            HubCall::SetPrWatchActive { active } => { self.set_pr_watch_active(active); json!({"active": active}) },
            HubCall::ThreadSendPrFixes { thread_id, include_checks, include_comments } => self.thread_send_pr_fixes(thread_id, include_checks, include_comments),
            HubCall::CompactThread { thread_id } => self.compact_thread(&thread_id),
            HubCall::RunAgain { thread_id } => self.run_again(&thread_id),
            HubCall::QueueMessage { thread_id, prompt } => self.queue_message(thread_id, prompt),
            HubCall::FollowUpTake { thread_id, index } => self.take_queued_message(&thread_id, index),
            HubCall::FollowUpSendNow { thread_id, index: Some(index) } => self.send_queued_now(&thread_id, index),
            HubCall::FollowUpSendNow { thread_id, index: None } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                if self.threads[thread_index].is_busy() {
                    self.cancel_turn(thread_index);
                }
                self.send_follow_ups(thread_index);
                json!({ "threadId": thread_id, "sent": true })
            }
            HubCall::TakeInbox { thread_id } => match self.take_inbox(&thread_id) {
                Some(text) => json!({ "text": text }),
                None => json!({}),
            },
            HubCall::ReadThread { thread_id } => match self.thread(&thread_id) {
                Some(thread) => self.thread_summary(thread, true),
                None => error("no such thread"),
            },
            HubCall::StopThread { thread_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                self.cancel_turn(thread_index);
                json!({ "threadId": thread_id, "stopRequested": true })
            }
            HubCall::Project(project_call) => self.on_project_call(project_call),
            HubCall::PickAgent { provider } => match self.pick_agent(provider.as_deref()) {
                Some(agent_index) => {
                    let slot = self.pool.agent(agent_index);
                    json!({ "agent": slot.spec.id, "provider": slot.spec.provider, "turnsToday": self.turns_today_of(agent_index) })
                }
                None => error("no free agent right now"),
            },
            HubCall::ThreadDiff { thread_id } => match self.thread(&thread_id) {
                Some(thread) => thread_diff(thread),
                None => error("no such thread"),
            },
            HubCall::ReviewWithWorker { thread_id, agent_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                let thread = &self.threads[thread_index];
                let task = thread
                    .items
                    .iter()
                    .find_map(|item| match item {
                        ChatItem::User(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .unwrap_or("");
                let diff_json = thread_diff(thread);
                let diff = diff_json["files"]
                    .as_array()
                    .map(|files| {
                        files
                            .iter()
                            .filter_map(|file| {
                                let path = file["path"].as_str()?;
                                let diff = file["diff"].as_str()?;
                                Some(format!("--- {path}\n{diff}"))
                            })
                            .collect::<Vec<String>>()
                            .join("\n\n")
                    })
                    .unwrap_or_default();
                let prompt = crate::reviewer::review_prompt(task, &diff);
                let cwd = thread.cwd.clone();
                let agent_id = agent_id.unwrap_or_else(|| "auto".to_string());
                let result = self.start_task(agent_id, prompt, Some(cwd), None, Vec::new(), None, None);
                if let Some(review_thread_id) = result.get("threadId").and_then(Value::as_str) {
                    json!({ "reviewThreadId": review_thread_id, "reviewing": thread_id })
                } else {
                    result
                }
            }
            HubCall::ThreadArchive { thread_id, archived } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                self.threads[thread_index].archived = archived;
                if archived {
                    self.delta_tracker.forget_thread(&thread_id);
                    self.lesson_from_finished_thread(thread_index);
                }
                self.save();
                json!({ "threadId": thread_id, "archived": archived })
            }
            HubCall::ThreadPin { thread_id, pinned } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                self.threads[thread_index].pinned = pinned;
                self.save();
                json!({ "threadId": thread_id, "pinned": pinned })
            }
            HubCall::GroupCreate { project, name, color } => {
                let group = self.groups.create(&project, &name, color);
                thread_groups::save_in_background(self.groups.clone());
                json!({ "group": group })
            }
            HubCall::GroupRename { group_id, name } => {
                if !self.groups.rename(&group_id, &name) { return error("no such group") }
                thread_groups::save_in_background(self.groups.clone());
                json!({ "group": self.groups.groups.iter().find(|group| group.id == group_id) })
            }
            HubCall::GroupSetColor { group_id, color } => {
                if !self.groups.set_color(&group_id, color) { return error("no such group") }
                thread_groups::save_in_background(self.groups.clone());
                json!({ "group": self.groups.groups.iter().find(|group| group.id == group_id) })
            }
            HubCall::GroupDelete { group_id } => {
                if !self.groups.delete(&group_id) { return error("no such group") }
                let mut threads_changed = false;
                for thread in &mut self.threads {
                    if thread.group_id.as_deref() == Some(&group_id) {
                        thread.group_id = None;
                        threads_changed = true;
                    }
                }
                thread_groups::save_in_background(self.groups.clone());
                if threads_changed { self.save(); }
                json!({ "groupId": group_id, "deleted": true })
            }
            HubCall::ThreadSetGroup { thread_id, group_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                if let Some(group_id) = &group_id {
                    let Some(group_project) = self.groups.project_of(group_id) else { return error("no such group") };
                    if !group_belongs_to_project(group_project, &self.threads[thread_index].cwd) {
                        return error("group belongs to another project");
                    }
                }
                self.threads[thread_index].group_id = group_id.clone();
                thread_groups::save_in_background(self.groups.clone());
                self.save();
                json!({ "threadId": thread_id, "groupId": group_id })
            }
            HubCall::ListGroups { project } => {
                let groups = project.map_or_else(|| self.groups.groups.clone(), |project| self.groups.in_project(&project));
                json!({ "groups": groups })
            }
            HubCall::RecentThreads => json!({ "threadIds": self.recent_threads() }),
            HubCall::ThreadSeen { thread_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                let turns = Some(self.threads[thread_index].turns);
                if self.threads[thread_index].seen_turns != turns {
                    self.threads[thread_index].seen_turns = turns;
                    self.save();
                }
                self.groups.touch_recent(&thread_id);
                thread_groups::save_in_background(self.groups.clone());
                json!({ "threadId": thread_id })
            }
            HubCall::ThreadExport { thread_id, folder } => {
                let Some(thread) = self.thread(&thread_id) else { return error("no such thread") };
                let agent_id = self.pool.agent(thread.agent_index).spec.id.clone();
                match orchestration::export_thread(thread, &agent_id, folder.as_deref()) {
                    Ok(path) => json!({ "threadId": thread_id, "file": path.to_string_lossy() }),
                    Err(export_error) => error(format!("export failed: {export_error}")),
                }
            }
            HubCall::ThreadRename { thread_id, title } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                let title = title.trim();
                if title.is_empty() {
                    return error("title is empty");
                }
                self.threads[thread_index].title = title.to_string();
                self.save();
                json!({ "threadId": thread_id, "title": title })
            }
            HubCall::ThreadBranch { thread_id, upto_item } => self.branch_thread(&thread_id, upto_item),
            HubCall::ThreadContinueFromFile { thread_id } => self.continue_thread_from_session_file(&thread_id),
            HubCall::ThreadDelete { thread_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                match self.delete_thread(thread_index) {
                    Ok(()) => json!({ "threadId": thread_id, "deleted": true }),
                    Err(message) => error(message),
                }
            }
            HubCall::ThreadDeleteMany { thread_ids } => match self.delete_threads(&thread_ids) {
                Ok(deleted) => json!({ "deleted": deleted }),
                Err(message) => error(message),
            },
            HubCall::ThreadSetCwd { thread_id, cwd } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                if self.threads[thread_index].state == ThreadState::Running {
                    return error("thread is running; stop it or wait first");
                }
                self.repoint_thread(thread_index, windows_folder(&cwd));
                json!({ "threadId": thread_id, "cwd": self.threads[thread_index].cwd })
            }
            HubCall::ThreadMove { thread_id, agent_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                let Some(agent_index) = self.agent_by_id_or_pick(&agent_id) else { return error(format!("no agent '{agent_id}'")) };
                if self.threads[thread_index].state == ThreadState::Running {
                    return error("thread is running; stop it or wait first");
                }
                self.move_thread(thread_index, agent_index);
                json!({ "threadId": thread_id, "agent": self.pool.agent(agent_index).spec.id })
            }
            HubCall::ThreadSetModel { thread_id, model } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                self.set_model(thread_index, model.clone());
                json!({ "threadId": thread_id, "model": model })
            }
            HubCall::ThreadSetEffort { thread_id, effort } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                self.set_effort(thread_index, effort.clone());
                json!({ "threadId": thread_id, "effort": effort })
            }
            HubCall::ThreadWarm { thread_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                self.open_session(thread_index);
                json!({ "threadId": thread_id })
            }
            HubCall::ThreadSetRouting { thread_id, on } => self.set_thread_routing(&thread_id, on),
            HubCall::Usage => json!({ "agents": self.agent_rows() }),
            HubCall::TemplatesList => json!({ "templates": orchestration::template_names() }),
            HubCall::RestartOpencode => json!({ "restarted": self.restart_opencode_agents() }),
            HubCall::RestartAgent { agent_id } => {
                let Some(agent_index) = self.pool.index_of(&agent_id) else { return error(format!("no agent '{agent_id}'")) };
                let pool = self.pool.clone();
                tokio::spawn(async move { pool.restart(agent_index).await });
                json!({ "agent": agent_id, "restarting": true })
            }
            HubCall::SetAgentHidden { agent_id, hidden } => {
                if let Err(failure) = agent::settings::set_agent_hidden(&agent_id, hidden) {
                    return error(format!("{failure:#}"));
                }
                if let Some(agent_index) = self.pool.index_of(&agent_id) {
                    self.pool.set_hidden(agent_index, hidden);
                    if hidden {
                        let pool = self.pool.clone();
                        tokio::spawn(async move { pool.stop(agent_index).await });
                    }
                }
                if hidden {
                    if self.pool.index_of(&agent_id).is_none() && !self.hidden_accounts.iter().any(|(id, _, _)| id == &agent_id) {
                        self.hidden_accounts.extend(agent::settings::hidden_agents().into_iter().filter(|(id, _, _)| id == &agent_id));
                    }
                } else {
                    self.hidden_accounts.retain(|(id, _, _)| id != &agent_id);
                }
                json!({ "agent": agent_id, "hidden": hidden })
            }
            HubCall::SetMiraiAgent { provider, enabled, model } => self.set_mirai_agent(&provider, enabled, model.as_deref()),
            HubCall::RemoveAgent { agent_id } => {
                if let Err(failure) = agent::accounts::remove_account(&agent_id) {
                    return error(format!("{failure:#}"));
                }
                if let Some(agent_index) = self.pool.index_of(&agent_id) {
                    self.pool.set_hidden(agent_index, true);
                    let pool = self.pool.clone();
                    tokio::spawn(async move { pool.stop(agent_index).await });
                    if self.default_agent == agent_index {
                        if let Some(next) = (0..self.pool.agent_count()).find(|&i| i != agent_index && !self.pool.is_hidden(i)) {
                            self.default_agent = next;
                            self.spare = None;
                            self.save_preferences();
                        }
                    }
                }
                self.hidden_accounts.retain(|(id, _, _)| id != &agent_id);
                json!({ "agent": agent_id, "removed": true })
            }
            HubCall::SetDefaultAgent { agent_id } => {
                let Some(agent_index) = self.pool.index_of(&agent_id) else { return error(format!("no agent '{agent_id}'")) };
                self.default_agent = agent_index;
                self.spare = None;
                self.save_preferences();
                json!({ "defaultAgent": agent_id })
            }
            HubCall::SetKeepReady { enabled } => {
                self.keep_agents_ready = enabled;
                self.save_preferences();
                json!({ "keepAgentsReady": enabled })
            }
            HubCall::SetKeepWarm { agent_id, on } => {
                self.keep_warm_accounts.retain(|id| id != &agent_id);
                if on {
                    self.keep_warm_accounts.push(agent_id.clone());
                }
                self.save_preferences();
                json!({ "keepWarm": on, "agent": agent_id })
            }
            HubCall::SetTheme { dark } => {
                self.dark_theme = dark;
                self.save_preferences();
                json!({ "theme": if dark { "dark" } else { "light" } })
            }
            HubCall::KaggleRefresh => {
                self.kaggle_checking = true;
                let messages = self.messages.clone();
                tokio::task::spawn_blocking(move || {
                    let status = agent::kaggle::status().map_err(|status_error| status_error.to_string());
                    let _ = messages.send(HubMessage::KaggleChecked { status });
                });
                json!({ "checking": true })
            }
            HubCall::RefreshQuotas => {
                let quota_agents: Vec<usize> = (0..self.pool.agent_count()).filter(|&index| self.pool.reports_quota(index)).collect();
                for &agent_index in &quota_agents {
                    let pool = self.pool.clone();
                    tokio::spawn(async move {
                        let _ = pool.refresh_quota(agent_index).await;
                    });
                }
                json!({ "checking": quota_agents.len() })
            }
            HubCall::SetNotifications { on } => {
                self.notifications = on;
                self.save_preferences();
                json!({ "notifications": on })
            }
            HubCall::SetSpeakResults { on } => {
                self.speak_results = on;
                self.save_preferences();
                if on {
                    agent::voice::say("Voice replies are on.");
                }
                json!({ "speakResults": on })
            }
            HubCall::ReviewSeen { thread_id, reader_thread } => {
                let reader_started_it = self.thread(&thread_id).is_some_and(|thread| reader_thread.is_some() && thread.parent_thread_id == reader_thread);
                if reader_started_it {
                    self.mark_reviewed(&thread_id);
                }
                json!({ "threadId": thread_id })
            }
            HubCall::ListReviews { caller_thread } => {
                let waiting: Vec<Value> = self
                    .threads
                    .iter()
                    .rev()
                    .filter(|thread| thread.review == Review::Waiting && crate::family::is_reviewed_by(thread, caller_thread.as_deref()))
                    .map(|thread| self.thread_summary(thread, true))
                    .collect();
                json!({ "waiting": waiting })
            }
            HubCall::ReviewFix { thread_id, note, caller_thread } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                if !crate::family::is_reviewed_by(&self.threads[thread_index], caller_thread.as_deref()) {
                    return error("this thread was not started by you, so you cannot send it a review fix");
                }
                if self.threads[thread_index].state == ThreadState::Running {
                    return error("thread is still running");
                }
                self.submit(thread_index, format!("Review found problems. Fix them, then stop:\n{note}"));
                json!({ "threadId": thread_id, "review": "fix_sent" })
            }
            HubCall::Scorecard { days } => scorecard_json(days),
            HubCall::StartChain { cwd, steps, parent_thread_id } => self.start_chain(cwd, steps, parent_thread_id),
            HubCall::ListChains => self.chains_json(),
            HubCall::CancelChain { chain_id } => self.cancel_chain(&chain_id),
            HubCall::ResumeChain { chain_id } => self.resume_chain(&chain_id),
            HubCall::DropChain { chain_id } => self.cancel_chain(&chain_id),
            HubCall::ClearNotice => {
                self.notice = None;
                json!({ "ok": true })
            }
            HubCall::TeamStart { task, cwd, leader_agent, leader_model, leader_effort, members, growth, max_size } => self.team_start(task, cwd, leader_agent, leader_model, leader_effort, members, growth, max_size),
            HubCall::TeamPost { team_id, caller_thread, text, reply_to } => self.team_post(team_id, caller_thread, text, reply_to),
            HubCall::TeamNoteAdd { team_id, caller_thread, kind, text, owner } => self.team_note_add(team_id, caller_thread, kind, text, owner),
            HubCall::TeamNoteDone { team_id, caller_thread, note_id, done } => self.team_note_done(team_id, caller_thread, note_id, done),
            HubCall::TeamNoteRemove { team_id, caller_thread, note_id } => self.team_note_remove(team_id, caller_thread, note_id),
            HubCall::TeamHandoff { caller_thread, task, from, to, reason } => self.team_handoff(caller_thread, task, from, to, reason),
            HubCall::TeamReview { caller_thread, file, text, findings } => self.team_review(caller_thread, file, text, findings),
            HubCall::TeamRead { team_id, caller_thread, since } => self.team_read(team_id, caller_thread, since),
            HubCall::TeamAddMember { team_id, caller_thread, spec } => self.team_add_member(team_id, caller_thread, spec),
            HubCall::TeamAnswer { team_id, post_id, approve } => self.team_answer_request(team_id, post_id, approve),
            HubCall::TeamRemoveMember { team_id, caller_thread, name } => self.team_remove_member(team_id, caller_thread, name),
            HubCall::TeamSeen { team_id } => self.team_mark_seen(&team_id),
            HubCall::PermissionAnswer { thread_id, request_id, option_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                let answer = match option_id {
                    Some(id) => agent::acp::PermissionAnswer::Selected(id),
                    None => agent::acp::PermissionAnswer::Cancelled,
                };
                if !self.send_permission_answer(thread_index, request_id, answer) {
                    return error("no session");
                }
                json!({ "threadId": thread_id, "answered": true })
            }
            HubCall::ThreadSetAccess { thread_id, level } => self.set_thread_access(&thread_id, level),
            HubCall::AllowCommand { thread_id, command } => self.allow_command(&thread_id, &command),
            HubCall::ForgetCommand { thread_id, command } => self.forget_command(&thread_id, &command),
            HubCall::RoadmapPropose { thread_id, steps } => self.propose_roadmap(&thread_id, steps),
            HubCall::RoadmapApprove { thread_id } => self.roadmap_approve(thread_id),
            HubCall::RoadmapEdit { thread_id } => self.roadmap_edit(&thread_id),
            HubCall::ThreadSetMode { thread_id, mode_id } if Hub::is_plan_first_mode(&mode_id) => self.select_plan_first(&thread_id),
            HubCall::ThreadSetMode { thread_id, mode_id } => {
                let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
                self.leave_plan_first(&thread_id);
                let thread = &mut self.threads[thread_index];
                let Some(session_id) = thread.session_id.clone() else { return error("no session") };
                let mode_config_id = thread.mode_config_id.clone();
                thread.current_mode = Some(mode_id.clone());
                let agent_index = thread.agent_index;
                let pool = self.pool.clone();
                let answer = json!({ "threadId": thread_id, "mode": mode_id });
                tokio::spawn(async move {
                    if let Ok(connection) = pool.wake(agent_index).await {
                        let _ = connection.set_mode(&session_id, &mode_id, mode_config_id.as_deref()).await;
                    }
                });
                answer
            }
        }
    }
}
