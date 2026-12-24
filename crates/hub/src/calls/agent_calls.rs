use super::*;

fn has_unreviewed_changes(thread: &agent::thread::Thread) -> bool {
    matches!(thread.review, agent::thread::Review::Waiting | agent::thread::Review::FixSent)
}

impl Hub {
    pub(crate) fn agent_by_id_or_pick(&self, agent_id: &str) -> Option<usize> {
        self.pool.index_of(agent_id).or_else(|| self.pick_agent(Some(agent_id)))
    }

    /// Sends now, or queues as a follow-up when the thread is running.
    pub(crate) fn send_message(&mut self, thread_id: String, prompt: String) -> Value {
        self.send_message_as(thread_id, prompt, true)
    }

    /// A note from Mirai itself (a worker finished, the roadmap was approved): never starts plan-first research.
    pub(crate) fn send_internal_message(&mut self, thread_id: String, prompt: String) -> Value {
        self.send_message_as(thread_id, prompt, false)
    }

    fn send_message_as(&mut self, thread_id: String, prompt: String, from_user: bool) -> Value {
        let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
        if self.threads[thread_index].is_busy() {
            return self.queue_follow_up(thread_index, prompt, false);
        }
        let original_prompt = prompt.clone();
        let researching_prompt = if from_user { self.plan_first_prompt(thread_index, prompt.clone()) } else { prompt.clone() };
        if researching_prompt != original_prompt {
            self.submit(thread_index, researching_prompt);
            crate::compact::relabel_last_user_message(&mut self.threads[thread_index], &original_prompt);
            return json!({ "threadId": thread_id, "sent": true, "planFirst": "researching" });
        }
        let (prompt, is_plan_request) = self.apply_routing(thread_index, prompt);
        self.submit(thread_index, prompt);
        if is_plan_request {
            crate::compact::relabel_last_user_message(&mut self.threads[thread_index], &original_prompt);
        }
        json!({ "threadId": thread_id, "sent": true })
    }

    pub(crate) fn start_task(&mut self, agent_id: String, prompt: String, cwd: Option<String>, model: Option<String>, owns: Vec<String>, template: Option<String>, parent_thread_id: Option<String>) -> Value {
        self.start_task_with_lock(agent_id, prompt, cwd, model, owns, template, parent_thread_id, true)
    }

    /// Team helpers pass `office_lock: false`: the leader hands them work, they get full access.
    pub(crate) fn start_task_with_lock(&mut self, agent_id: String, prompt: String, cwd: Option<String>, model: Option<String>, owns: Vec<String>, template: Option<String>, parent_thread_id: Option<String>, office_lock: bool) -> Value {
        if let Some(refusal) = parent_thread_id.as_deref().and_then(|parent_id| crate::family::refusal_to_start(&self.threads, parent_id)) {
            return error(refusal);
        }
        let Some(agent_index) = self.agent_by_id_or_pick(&agent_id) else {
            return error(format!("no free agent for '{agent_id}'; call agents_list or usage"));
        };
        if self.pool.agent(agent_index).spec.terminal_only {
            return error(format!("'{agent_id}' runs only in a terminal tab (no ACP), so it cannot take tasks; pick another agent"));
        }
        let prompt = match template.as_deref() {
            None => prompt,
            Some(name) => match orchestration::template_text(name) {
                Some(text) => orchestration::prompt_with_template(&prompt, &text),
                None => return error(format!("no template '{name}'; call templates_list")),
            },
        };
        let cwd = cwd.map(|folder| windows_folder(&folder)).unwrap_or_else(|| self.working_folder.clone());
        // Check whether any running thread in the same cwd already owns an overlapping path.
        if !owns.is_empty() {
            let running: Vec<owns_guard::RunningThread<'_>> = self
                .threads
                .iter()
                .filter(|thread| {
                    (thread.state == agent::thread::ThreadState::Running || has_unreviewed_changes(thread))
                        && !thread.owned_files.is_empty()
                })
                .map(|thread| owns_guard::RunningThread {
                    thread_id: &thread.id,
                    cwd: &thread.cwd,
                    owns: &thread.owned_files,
                })
                .collect();
            if let Some((blocking_id, conflicting_path)) =
                owns_guard::overlapping_owner(&owns, &running, &cwd)
            {
                return error(format!(
                    "path {conflicting_path} is owned by thread {blocking_id} (running, or finished with changes not yet reviewed); review it with thread_diff, wait, or pick other files"
                ));
            }
        }
        if let (true, Err(problem)) = (office_lock, office::lock::owns_required(&cwd, &owns)) {
            return error(problem);
        }
        let backup_note = backup_owned_files(&cwd, &owns);
        let thread_index = self.new_task_thread_in(agent_index, cwd);
        if model.is_some() {
            self.threads[thread_index].wanted_model = model;
        }
        if let Some(note) = backup_note {
            self.threads[thread_index].items.push(ChatItem::Note(note));
        }
        self.threads[thread_index].owned_files = owns;
        self.threads[thread_index].access = self.child_access(parent_thread_id.as_deref());
        self.threads[thread_index].parent_thread_id = parent_thread_id;
        self.threads[thread_index].started_by_task = true;
        self.submit(thread_index, prompt);
        json!({ "threadId": self.threads[thread_index].id, "agent": self.pool.agent(agent_index).spec.id })
    }

    pub fn agent_rows(&self) -> Vec<Value> {
        self.pool
            .all_agents()
            .iter()
            .enumerate()
            .map(|(agent_index, slot)| {
                let status = slot.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let cached = if status.quota.is_none() { agent::quota_cache::recall(&slot.spec.id) } else { None };
                json!({
                    "id": slot.spec.id,
                    "name": slot.spec.display_name,
                    "provider": slot.spec.provider,
                    "state": format!("{:?}", status.state).to_lowercase(),
                    "defaultModel": slot.spec.default_model,
                    "limited": status.limit.is_some(),
                    "limitResetAt": status.limit.as_ref().map(|limit| limit.reset_at.clone()).filter(|reset_at| !reset_at.is_empty()),
                    "turnsToday": self.turns_today_of(agent_index),
                    "ramMb": status.usage.ram_bytes / 1_048_576,
                    "cpuPercent": status.cpu_percent,
                    "restarts": status.restarts,
                    "limitMessage": status.limit.as_ref().map(|limit| limit.message.clone()).or_else(|| down_reason(&status)),
                    "quota": status.quota.as_ref().or(cached.as_ref().map(|entry| &entry.quota)),
                    "quota_seen_at": cached.as_ref().map(|entry| entry.seen_at),
                    "isDefault": agent_index == self.default_agent,
                    "terminal_only": slot.spec.terminal_only,
                    "hidden": self.pool.is_hidden(agent_index),
                })
            })
            .chain(self.hidden_accounts.iter().map(|(agent_id, name, provider)| {
                json!({ "id": agent_id, "name": name, "provider": provider, "state": "off", "hidden": true, "turnsToday": 0, "ramMb": 0 })
            }))
            .collect()
    }
}

/// Why an agent that stopped restarting is down: the last log line `mark_down` wrote.
fn down_reason(status: &agent::pool::AgentStatus) -> Option<String> {
    if status.state != agent::pool::AgentState::Down {
        return None;
    }
    status.recent_logs.back().cloned()
}
