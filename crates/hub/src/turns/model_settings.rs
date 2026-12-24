use super::*;

impl Hub {
    pub fn set_effort(&mut self, thread_index: usize, effort: String) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        thread.wanted_effort = Some(effort.clone());
        thread.effort = Some(effort.clone());
        let (Some(session_id), Some(config_id)) = (thread.session_id.clone(), thread.effort_config_id.clone()) else { return };
        let agent_index = thread.agent_index;
        let pool = self.pool.clone();
        tokio::spawn(async move {
            if let Ok(connection) = pool.wake(agent_index).await {
                let _ = connection.set_config_option(&session_id, &config_id, &effort).await;
            }
        });
    }

    pub fn set_model(&mut self, thread_index: usize, model_id: String) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        thread.wanted_model = Some(model_id.clone());
        let agent_index = thread.agent_index;
        let Some(session_id) = thread.session_id.clone().filter(|_| self.pool.agent(agent_index).spec.protocol != Protocol::Codex) else {
            // No session yet (or Codex, which sends the model with each turn): the pick shows at once and is applied when the session opens.
            thread.model = Some(model_id);
            return;
        };
        let previous_model = thread.model.replace(model_id.clone());
        let model_config_id = thread.model_config_id.clone();
        let pool = self.pool.clone();
        let messages = self.messages.clone();
        tokio::spawn(async move {
            let changed = async { pool.wake(agent_index).await?.set_model(&session_id, &model_id, model_config_id.as_deref()).await }.await;
            let model = match changed {
                Ok(()) => Ok(model_id),
                Err(error) => Err((previous_model, error.to_string())),
            };
            let _ = messages.send(HubMessage::ModelChanged { thread_index, session_id, model });
        });
    }

    /// Ignored when the thread moved to another session meanwhile: a late answer must not touch the new one.
    pub(crate) fn on_model_changed(&mut self, thread_index: usize, session_id: String, model: Result<String, (Option<String>, String)>) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        if thread.session_id.as_deref() != Some(session_id.as_str()) {
            return;
        }
        match model {
            Ok(model) => thread.items.push(ChatItem::Note(format!("model → {model}"))),
            Err((previous_model, error)) => {
                thread.model = previous_model.clone();
                thread.wanted_model = previous_model;
                thread.items.push(ChatItem::Error(format!("model change failed: {error}")));
            }
        }
    }

    /// Limited accounts are pinged with a tiny prompt: after their reset time, or every 30 min
    /// when the reset time is unknown. A normal answer clears the limit.
    pub(crate) fn ping_limited_accounts(&mut self) {
        let now = agent::settings::now_iso_utc();
        for (agent_index, slot) in self.pool.all_agents().iter().enumerate() {
            let mut status = slot.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(limit) = status.limit.clone() else { continue };
            let since_last_ping = status.last_limit_ping.map(|ping| ping.elapsed()).unwrap_or(Duration::MAX);
            let due = if limit.reset_at.is_empty() {
                since_last_ping > LIMIT_PING_EVERY
            } else {
                limit.reset_at <= now && since_last_ping > LIMIT_PING_AFTER_RESET_EVERY
            };
            // A limited account is usually stopped (idle shutdown): the ping starts it. Busy, starting or down ones wait.
            if !due || !matches!(status.state, AgentState::Ready | AgentState::Frozen | AgentState::Stopped) {
                continue;
            }
            status.last_limit_ping = Some(std::time::Instant::now());
            drop(status);
            let pool = self.pool.clone();
            let messages = self.messages.clone();
            let cwd = self.working_folder.clone();
            let model = slot.spec.default_model.clone().filter(|_| slot.spec.protocol == Protocol::Codex);
            tokio::spawn(async move {
                let answer = async {
                    let (connection, session) = pool.new_session(agent_index, &cwd).await?;
                    let turn = TurnInput { model: model.as_deref(), ..TurnInput::text("Reply with the word OK only.") };
                    connection.prompt(&session.session_id, turn).await
                }
                .await;
                let back = matches!(&answer, Ok(stop_reason) if stop_reason == "end_turn");
                let _ = messages.send(HubMessage::LimitPinged { agent_index, back });
            });
        }
    }

    /// After the OpenCode config changed: restart every OpenCode agent so it reads the file again.
    pub fn restart_opencode_agents(&mut self) -> Vec<String> {
        let opencode_agents: Vec<usize> = (0..self.pool.agent_count()).filter(|&index| self.pool.agent(index).spec.provider == "opencode").collect();
        for &agent_index in &opencode_agents {
            let pool = self.pool.clone();
            tokio::spawn(async move { pool.restart(agent_index).await });
        }
        self.spare = None;
        opencode_agents.iter().map(|&index| self.pool.agent(index).spec.id.clone()).collect()
    }

    /// True when the session is a hidden one-shot: its message text is kept for the asker, nothing else.
    /// Drops old updates for sessions still not matched to a thread.
    pub(crate) fn prune_early_updates(&mut self) {
        self.early_updates.retain(|_, (arrived, _)| arrived.elapsed() < EARLY_UPDATES_KEPT_FOR);
    }

    pub(super) fn collect_quiet_text(&self, session_id: &str, update: &serde_json::Value) -> bool {
        let mut quiet = self.quiet_text.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(collected) = quiet.get_mut(session_id) else { return false };
        if update.get("sessionUpdate").and_then(|kind| kind.as_str()) == Some("agent_message_chunk") {
            if let Some(chunk) = update.pointer("/content/text").and_then(|text| text.as_str()) {
                collected.push_str(chunk);
            }
        }
        true
    }

    pub fn on_pool_event(&mut self, pool_event: PoolEvent) {
        match pool_event.event {
            AgentEvent::SessionUpdate { session_id, update } if self.collect_quiet_text(&session_id, &update) => {}
            AgentEvent::SessionUpdate { session_id, update } => match self.session_to_thread.get(&session_id) {
                Some(&thread_index) => {
                    self.threads[thread_index].apply_update(&update);
                    self.on_session_step(thread_index, &update);
                    if update.get("sessionUpdate").and_then(|kind| kind.as_str()) == Some("current_mode_update") {
                        self.keep_mode_asking(thread_index);
                    }
                    self.refresh_disk_diffs(thread_index, false);
                }
                None => {
                    self.prune_early_updates();
                    let (_, waiting) = self.early_updates.entry(session_id).or_insert_with(|| (std::time::Instant::now(), Vec::new()));
                    if waiting.len() < MAX_EARLY_UPDATES_PER_SESSION {
                        waiting.push(update);
                    }
                }
            },
            AgentEvent::Exited => {
                if matches!(&self.spare, Some((agent_index, _, _)) if *agent_index == pool_event.agent_index) {
                    self.spare = None;
                }
                let stopped_when_idle = self.pool.agent(pool_event.agent_index).status.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).state == AgentState::Stopped;
                let note = if stopped_when_idle {
                    "agent stopped while idle; the next message starts it and carries this chat over"
                } else {
                    "agent restarted; the next message carries this chat over"
                };
                for (thread_index, thread) in self.threads.iter_mut().enumerate() {
                    if thread.agent_index != pool_event.agent_index || thread.session_id.is_none() {
                        continue;
                    }
                    if let Some(session_id) = thread.session_id.take() {
                        self.session_to_thread.remove(&session_id);
                    }
                    if thread.state == ThreadState::Running {
                        thread.finish_turn(Some("agent exited; it restarts by itself".into()));
                    }
                    thread.items.push(ChatItem::Note(note.into()));
                    self.carry_pending[thread_index] = true;
                }
            }
            AgentEvent::PermissionRequest { session_id, request } => {
                match self.session_to_thread.get(&session_id).copied() {
                    Some(thread_index) if self.reject_if_plan_blocks(thread_index, &session_id, &request) => {}
                    Some(thread_index) => {
                        self.threads[thread_index].pending_permission = Some(request);
                        agent::sounds::play(agent::sounds::Sound::ApprovalNeeded);
                    }
                    None => eprintln!("mirai: permission request for session {session_id} has no thread; nobody can answer it"),
                }
            }
            AgentEvent::UsageUpdate { session_id, usage } => {
                if let Some(&thread_index) = self.session_to_thread.get(&session_id) {
                    self.threads[thread_index].usage = Some(usage);
                }
            }
            AgentEvent::PlanUpdate { session_id, entries } => {
                if let Some(&thread_index) = self.session_to_thread.get(&session_id) {
                    self.threads[thread_index].plan = entries.into_iter().map(|e| (e.content, e.status)).collect();
                    self.sync_plan_steps(thread_index);
                }
            }
            AgentEvent::CommandsUpdate { session_id, commands } => {
                if let Some(&thread_index) = self.session_to_thread.get(&session_id) {
                    self.threads[thread_index].commands = commands;
                }
            }
            AgentEvent::Log(_) | AgentEvent::Quota(_) => {}
        }
    }
}
