use super::*;

/// A session that has not opened by then is reported as failed, so the model picker stops loading.
const SESSION_OPEN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(75);

impl Hub {
    /// Fills the model and effort lists of a thread that has no session yet from its account's last session.
    /// Never touches the thread's chosen model; a session counts as ready only through `session_id`.
    pub(crate) fn prefill_models_from_cache(thread: &mut Thread, agent_id: &str) {
        if thread.session_id.is_some() || !thread.models.is_empty() {
            return;
        }
        let Some(cached) = agent::model_cache::lookup(agent_id) else { return };
        thread.models = cached.models;
        thread.model_notes = cached.model_notes;
        thread.efforts = cached.efforts;
    }

    pub(crate) fn prefill_thread_models(&mut self, thread_index: usize) {
        let agent_id = self.pool.agent(self.threads[thread_index].agent_index).spec.id.clone();
        Self::prefill_models_from_cache(&mut self.threads[thread_index], &agent_id);
    }

    /// After a normal turn end: ownership warning, desktop notification.
    pub(super) fn after_turn(&mut self, thread_index: usize) {
        let thread = &mut self.threads[thread_index];
        let touched: Vec<String> = thread.files_touched.iter().cloned().collect();
        let outside = orchestration::files_outside_owned(&touched, &thread.owned_files, &thread.cwd);
        if !outside.is_empty() {
            let names: Vec<String> = outside.iter().map(|path| relative_path(path, &thread.cwd)).collect();
            thread.items.push(ChatItem::Error(format!("touched files outside its part: {}", names.join(", "))));
        }
        let thread = &self.threads[thread_index];
        let failed = thread.state == ThreadState::Failed;
        if failed || thread.last_turn.is_some_and(|took| took >= NOTIFY_AFTER) {
            let state = match (failed, thread.review) {
                (true, _) => "failed",
                (false, Review::Waiting) => "done, ready for review",
                (false, _) => "done",
            };
            let agent_id = self.pool.agent(thread.agent_index).spec.id.clone();
            let title = thread.title.clone();
            self.notify_user(&format!("{agent_id} {state}"), &title);
        }
        if self.speak_results {
            let files = thread.changes.len().max(thread.files_touched.len());
            let name = self.pool.agent(thread.agent_index).spec.display_name.clone();
            agent::voice::say(&agent::voice::turn_sentence(&name, failed, files));
        }
    }

    /// Running turns with no agent output for a while get one note and a status bar notice.
    pub(crate) fn warn_stalled_threads(&mut self) {
        let mut stalled_titles = Vec::new();
        for thread in self.threads.iter_mut() {
            if thread.state == ThreadState::Running && !thread.stall_warned && thread.last_activity.elapsed() >= STALL_AFTER {
                thread.stall_warned = true;
                thread.items.push(ChatItem::Note(format!("no output for {} min, may be stuck (stop it from the composer)", STALL_AFTER.as_secs() / 60)));
                stalled_titles.push(thread.title.clone());
            }
        }
        if !stalled_titles.is_empty() {
            self.notice = Some(format!("stuck? {}", stalled_titles.join(", ")));
        }
    }

    pub fn open_session(&mut self, thread_index: usize) {
        let thread = &mut self.threads[thread_index];
        // A stopped agent starts inside new_session; only a down one waits for a restart.
        if thread.session_id.is_some() || thread.session_opening {
            return;
        }
        if self.pool.is_down(thread.agent_index) {
            let needs_sign_in = self.pool.agent(thread.agent_index).status.lock().map(|status| agent::login_needed::status_needs_sign_in(&status)).unwrap_or(false);
            let message = if needs_sign_in { "Sign in needed: log in to this account, then restart it." } else { "This account is down. Restart it in Accounts, or pick another." };
            thread.session_error = Some(message.into());
            if thread.queued_prompt.take().is_some() {
                thread.finish_turn(Some(format!("could not open a session: {message}")));
            }
            return;
        }
        thread.session_opening = true;
        thread.session_error = None;
        let agent_index = thread.agent_index;
        let cwd = thread.cwd.clone();
        let wanted_model = thread.wanted_model.clone();
        let wanted_effort = thread.wanted_effort.clone();
        let ask_permissions = asks_permissions(thread);
        let caller = agent::mcp_router::MiraiCaller::thread(&thread.id, thread.started_by_you());
        // Taken, so a later reopen starts fresh instead of replaying the history a second time.
        let load_session_id = thread.load_session_id.take();
        let pool = self.pool.clone();
        let messages = self.messages.clone();
        let agent_id = self.pool.agent(agent_index).spec.id.clone();
        tokio::spawn(async move {
            let opened = async {
                let (connection, mut info) = match &load_session_id {
                    Some(session_id) => {
                        if ask_permissions {
                            pool.wake(agent_index).await?.set_permission_policy(session_id, agent::acp::PermissionPolicy::Ask).await;
                        }
                        let (connection, mut info) = pool.load_session(agent_index, &cwd, session_id, &caller).await?;
                        // Some agents (Kiro) answer session/load without model and mode lists. The account's cached
                        // lists are used when there are any (modes are not cached; the thread keeps the modes it knows).
                        // Only with no cache is a new session opened to borrow the lists.
                        if info.models.is_empty() && info.modes.is_empty() {
                            if let Some(cached) = agent::model_cache::lookup(&agent_id) {
                                info.models = cached.models;
                                info.model_notes = cached.model_notes;
                                info.efforts = cached.efforts;
                            } else if let Some(fresh) = pool.borrow_session_lists(agent_index, &cwd).await {
                                info.models = fresh.models;
                                info.model_notes = fresh.model_notes;
                                info.model_config_id = fresh.model_config_id;
                                info.current_model = info.current_model.or(fresh.current_model);
                                info.efforts = fresh.efforts;
                                info.effort_config_id = fresh.effort_config_id;
                                info.modes = fresh.modes;
                                info.mode_config_id = fresh.mode_config_id;
                                info.current_mode = info.current_mode.or(fresh.current_mode);
                            }
                        }
                        (connection, info)
                    }
                    None => pool.new_session_as(agent_index, &cwd, &caller).await?,
                };
                // Before the session is handed out, so no tool call of a thread you started is ever allowed without you.
                if ask_permissions {
                    connection.set_permission_policy(&info.session_id, agent::acp::PermissionPolicy::Ask).await;
                }
                let mut model_problem = None;
                if let Some(wanted) = wanted_model.filter(|_| !info.models.is_empty()) {
                    match offered_model(&wanted, &info.models) {
                        Some(model) if Some(&model) == info.current_model.as_ref() => {}
                        Some(model) => match connection.set_model(&info.session_id, &model, info.model_config_id.as_deref()).await {
                            Ok(_) => info.current_model = Some(model),
                            Err(error) => model_problem = Some(format!("could not switch to {model}: {error}")),
                        },
                        None => {
                            // Wanted model is not offered on this account; silently use the default instead.
                            // (This happens when switching providers or accounts within the same provider.)
                        }
                    }
                }
                if let (Some(effort), Some(config_id)) = (wanted_effort, info.effort_config_id.clone()) {
                    if info.efforts.contains(&effort) && connection.set_config_option(&info.session_id, &config_id, &effort).await.is_ok() {
                        info.current_effort = Some(effort);
                    }
                }
                anyhow::Ok((info, model_problem))
            };
            let opened = match tokio::time::timeout(SESSION_OPEN_TIMEOUT, opened).await {
                Ok(result) => result,
                Err(_) => match pool.agent(agent_index).status.lock().ok().and_then(|status| agent::login_needed::recent_login_line(&status)) {
                    Some(login_line) => Err(anyhow::anyhow!("Sign in needed: {login_line}")),
                    None => Err(anyhow::anyhow!("the agent did not answer in {} seconds", SESSION_OPEN_TIMEOUT.as_secs())),
                },
            };
            match opened {
                Ok((info, model_problem)) => {
                    let current = info.current_model.clone();
                    let session_id = info.session_id.clone();
                    let _ = messages.send(HubMessage::SessionOpened { thread_index, agent_index, info });
                    if let Some(problem) = model_problem {
                        let _ = messages.send(HubMessage::ModelChanged { thread_index, session_id, model: Err((current, problem)) });
                    }
                }
                Err(error) => {
                    let _ = messages.send(HubMessage::SessionFailed { thread_index, error: error.to_string() });
                }
            }
        });
    }

    pub(crate) fn on_session_opened(&mut self, thread_index: usize, agent_index: usize, info: SessionInfo) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        thread.session_opening = false;
        if thread.agent_index != agent_index {
            // Moved to another account while this one was opening: open the new account's session now.
            self.open_session(thread_index);
            return;
        }
        thread.session_id = Some(info.session_id.clone());
        self.fresh_session[thread_index] = true;
        thread.apply_session_info(&info);
        crate::plan_mode::with_plan_first_mode(thread);
        if let Some(fallback) = info.resume_fallback.clone() {
            thread.items.push(ChatItem::Note(fallback));
        }
        thread.model =info.current_model.clone().or_else(|| thread.wanted_model.clone());
        // Always update: an empty list from the session is legitimate (account offers 0 available models).
        // The UI handles empty lists correctly (shows the current model as "the only one").
        thread.models = info.models.clone();
        thread.model_config_id = info.model_config_id.clone();
        thread.efforts = info.efforts.clone();
        thread.effort_config_id = info.effort_config_id.clone();
        thread.effort = thread.wanted_effort.clone().or(info.current_effort.clone());
        let waiting_updates = self.early_updates.remove(&info.session_id).map(|(_, updates)| updates).unwrap_or_default();
        for update in waiting_updates {
            thread.apply_update(&update);
        }
        let model_to_set = thread
            .wanted_model
            .as_ref()
            .and_then(|wanted| offered_model(wanted, &thread.models))
            .filter(|model| Some(model) != info.current_model.as_ref());
        let effort_to_set = thread
            .wanted_effort
            .clone()
            .filter(|effort| thread.effort_config_id.is_some() && thread.efforts.contains(effort) && Some(effort) != info.current_effort.as_ref());
        agent::model_cache::remember(&self.pool.agent(agent_index).spec.id, &info.models, &info.model_notes, &info.efforts);
        self.session_to_thread.insert(info.session_id, thread_index);
        if self.threads[thread_index].plan_phase().is_read_only() {
            self.switch_agent_mode(thread_index, true);
        }
        // A pick made while the session was opening must win over the list's default.
        if let Some(model) = model_to_set {
            self.set_model(thread_index, model);
        }
        if let Some(effort) = effort_to_set {
            self.set_effort(thread_index, effort);
        }
        if let Some(prompt) = self.threads[thread_index].queued_prompt.take() {
            self.run_turn(thread_index, prompt);
        }
    }

    pub(crate) fn on_session_failed(&mut self, thread_index: usize, error: String) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        thread.session_opening = false;
        thread.session_error = Some(error.clone());
        if thread.queued_prompt.take().is_some() {
            thread.finish_turn(Some(format!("could not open a session: {error}")));
        }
    }
}
