use super::*;

impl Hub {
    /// New empty thread. Threads are only appended, so indexes held by running turns stay valid.
    pub fn new_thread_in(&mut self, agent_index: usize, cwd: String) -> usize {
        // A chat started here: from now on the ready agents keep their spare sessions in this folder.
        self.warm_folder = cwd.clone();
        self.open_thread(agent_index, cwd, None, false)
    }

    /// A worker thread for `task_start`: marked before its session opens, so the session never asks for approval.
    pub fn new_task_thread_in(&mut self, agent_index: usize, cwd: String) -> usize {
        self.open_thread(agent_index, cwd, None, true)
    }

    /// A thread on a session the agent stored earlier (`session/load` replays it); it keeps the account's own model.
    pub fn reopen_stored_session(&mut self, agent_index: usize, cwd: String, session_id: String, title: String) -> usize {
        self.open_thread(agent_index, cwd, Some((session_id, title)), false)
    }

    pub(super) fn open_thread(&mut self, agent_index: usize, cwd: String, stored: Option<(String, String)>, started_by_task: bool) -> usize {
        let mut thread = Thread::new(agent_index, cwd);
        thread.started_by_task = started_by_task;
        thread.access = if started_by_task { agent::access::AccessLevel::Full } else { agent::store::load_preferences().default_access };
        let reopens_stored_session = stored.is_some();
        if let Some((session_id, title)) = stored {
            thread.load_session_id = Some(session_id);
            thread.title = title;
        }
        let spec = &self.pool.agent(agent_index).spec;
        thread.agent_label = spec.display_name.clone();
        crate::plan_mode::with_plan_first_mode(&mut thread);
        if !reopens_stored_session {
            let project_model = office::connection::link_holding(&thread.cwd).and_then(|link| link.default_model).filter(|model| !model.is_empty());
            thread.wanted_model = project_model.or_else(|| spec.default_model.clone());
            // House rule: workers think at a low level unless asked otherwise.
            thread.wanted_effort = (spec.protocol == Protocol::Codex).then(|| "low".to_string());
        }
        if !reopens_stored_session {
            thread.session_file = self.session_file_for(&thread.cwd, &thread.id);
        }
        self.threads.push(thread);
        self.carry_pending.push(false);
        self.fresh_session.push(false);
        let thread_index = self.threads.len() - 1;
        self.prefill_thread_models(thread_index);
        self.open_session(thread_index);
        thread_index
    }

    /// The folder of the project that holds `cwd`, if any.
    pub(super) fn project_folder_of(&self, cwd: &str) -> Option<String> {
        let known = projects::known_projects(&self.projects, &self.local_project_settings());
        projects::project_of(cwd, &known).map(|(folder, _)| folder)
    }

    /// The session summary file name for a thread, only when it works inside a project.
    pub(super) fn session_file_for(&self, cwd: &str, thread_id: &str) -> Option<String> {
        self.project_folder_of(cwd).map(|_| agent::thread::session_file_name("", thread_id))
    }

    /// A new thread in `project_folder` on the same agent, titled `title`. Its first message tells the agent to
    /// read `file_path` first. Nothing runs until you send.
    pub fn new_thread_from_file(&mut self, project_folder: String, agent_index: usize, title: String, file_path: String) -> usize {
        let thread_index = self.new_thread_in(agent_index, project_folder);
        let session_file = agent::thread::session_file_name(&title, &self.threads[thread_index].id);
        let thread = &mut self.threads[thread_index];
        thread.title = title;
        thread.continue_from_file = Some(file_path);
        thread.session_file = Some(session_file).filter(|_| thread.session_file.is_some());
        self.save();
        thread_index
    }

    /// Continues a thread in a new one that starts from its session summary file.
    pub fn continue_thread_from_session_file(&mut self, thread_id: &str) -> serde_json::Value {
        let Some(source_index) = self.thread_index_of(thread_id) else { return serde_json::json!({ "error": "no such thread" }) };
        let source = &self.threads[source_index];
        let Some(project_folder) = self.project_folder_of(&source.cwd) else { return serde_json::json!({ "error": "the thread has no project folder" }) };
        let Some(session_file) = source.session_file.clone() else { return serde_json::json!({ "error": "the thread has no session file" }) };
        let (agent_index, title, wanted_model) = (source.agent_index, format!("{} (cont.)", source.title), source.wanted_model.clone().or(source.model.clone()));
        let old_file = agent::project_memory::session_file_path(&project_folder, &session_file);
        let thread_index = self.new_thread_from_file(project_folder, agent_index, title, old_file);
        self.threads[thread_index].wanted_model = wanted_model;
        serde_json::json!({ "threadId": self.threads[thread_index].id })
    }

    /// A new thread on the same agent and folder with the chat up to item `upto_item`. The agent gets that
    /// chat as carried context with the first message, since a session cannot be forked.
    pub fn branch_thread(&mut self, thread_id: &str, upto_item: usize) -> serde_json::Value {
        let Some(source_index) = self.thread_index_of(thread_id) else { return serde_json::json!({ "error": "no such thread" }) };
        let source = &self.threads[source_index];
        let items: Vec<ChatItem> = source.items.iter().take(upto_item + 1).cloned().collect();
        let sent_at: std::collections::BTreeMap<usize, u64> = source.sent_at.iter().filter(|(index, _)| **index <= upto_item).map(|(index, at)| (*index, *at)).collect();
        let (agent_index, cwd, old_title) = (source.agent_index, source.cwd.clone(), source.title.clone());
        let (wanted_model, wanted_effort) = (source.wanted_model.clone().or(source.model.clone()), source.wanted_effort.clone().or(source.effort.clone()));
        let has_chat = items.iter().any(|item| matches!(item, ChatItem::User(_) | ChatItem::Agent(_)));
        let thread_index = self.new_thread_in(agent_index, cwd);
        let thread = &mut self.threads[thread_index];
        thread.title = format!("{old_title} (branch)");
        thread.items = items;
        thread.items.push(ChatItem::Note(format!("branched from \"{old_title}\"")));
        thread.sent_at = sent_at;
        thread.wanted_model = wanted_model;
        thread.wanted_effort = wanted_effort;
        let new_id = thread.id.clone();
        self.carry_pending[thread_index] = has_chat;
        self.save();
        serde_json::json!({ "threadId": new_id })
    }

    /// Only while nothing runs, because background work holds thread indexes.
    pub fn delete_thread(&mut self, thread_index: usize) -> Result<(), String> {
        self.remove_thread_at(thread_index)?;
        self.save();
        Ok(())
    }

    /// Deletes every listed thread and saves once. Unknown ids are skipped; returns how many were deleted.
    pub fn delete_threads(&mut self, thread_ids: &[String]) -> Result<usize, String> {
        let started = std::time::Instant::now();
        let mut indexes: Vec<usize> = thread_ids.iter().filter_map(|thread_id| self.thread_index_of(thread_id)).collect();
        indexes.sort_unstable();
        indexes.dedup();
        for &thread_index in indexes.iter().rev() {
            self.remove_thread_at(thread_index)?;
        }
        if !indexes.is_empty() {
            self.save();
        }
        eprintln!("[perf] hub delete {} threads took {:?}", indexes.len(), started.elapsed());
        Ok(indexes.len())
    }

    fn remove_thread_at(&mut self, thread_index: usize) -> Result<(), String> {
        let busy = self.threads.iter().any(|thread| thread.state == ThreadState::Running || thread.session_opening);
        if busy {
            return Err("a thread is running; wait for it, or archive this one instead".into());
        }
        if thread_index >= self.threads.len() {
            return Err("no such thread".into());
        }
        let removed = self.threads.remove(thread_index);
        let removed_id = removed.id.clone();
        self.forget_team_of_thread(&removed_id);
        agent::checkpoints::forget_thread(&removed_id);
        self.delta_tracker.forget_thread(&removed_id);
        self.delta_sessions.remove(&removed_id);
        self.routes.remove(&removed_id);
        self.check_states.remove(&removed_id);
        self.pending_answer_keys.remove(&removed_id);
        self.skip_cache_once.remove(&removed_id);
        self.saved_cache.borrow_mut().remove(&removed_id);
        self.stop_signals.remove(&removed_id);
        if let Some(session_id) = removed.session_id.as_deref() {
            self.pool.forget_session(session_id);
            self.quiet_text.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(session_id);
        }
        self.disk_diff_at.remove(&thread_index);
        if self.disk_diff_at.keys().any(|index| *index > thread_index) {
            let shifted = self.disk_diff_at.drain().map(|(index, at)| (if index > thread_index { index - 1 } else { index }, at)).collect();
            self.disk_diff_at = shifted;
        }
        self.carry_pending.remove(thread_index);
        self.fresh_session.remove(thread_index);
        self.session_to_thread.retain(|_, index| *index != thread_index);
        for index in self.session_to_thread.values_mut() {
            if *index > thread_index {
                *index -= 1;
            }
        }
        Ok(())
    }

    /// Move a thread to another agent (another provider or account). The chat carries over.
    pub fn move_thread(&mut self, thread_index: usize, agent_index: usize) {
        self.move_thread_with_note(thread_index, agent_index, true);
    }

    /// `announce` false: no "moved to" line (smart routing writes its own).
    pub(crate) fn move_thread_with_note(&mut self, thread_index: usize, agent_index: usize, announce: bool) {
        let thread = &mut self.threads[thread_index];
        if thread.state == ThreadState::Running || thread.agent_index == agent_index {
            return;
        }
        if let Some(old_session) = thread.session_id.take() {
            self.session_to_thread.remove(&old_session);
            self.pool.forget_session(&old_session);
        }
        self.delta_tracker.forget_thread(&thread.id);
        let new_agent = self.pool.agent(agent_index);
        let same_provider = self.pool.agent(thread.agent_index).spec.provider == new_agent.spec.provider;
        thread.agent_index = agent_index;
        thread.models.clear();
        thread.model_notes.clear();
        thread.efforts.clear();
        thread.model = None;
        // Same provider keeps the picked model (e.g. Sonnet on another Antigravity account).
        if !same_provider || thread.wanted_model.is_none() {
            thread.wanted_model = new_agent.spec.default_model.clone();
        }
        if announce {
            thread.items.push(ChatItem::Note(format!("moved to {}", new_agent.spec.display_name)));
        }
        self.carry_pending[thread_index] = thread.items.iter().any(|item| matches!(item, ChatItem::User(_)));
        self.prefill_thread_models(thread_index);
        self.open_session(thread_index);
    }

    /// Changes the folder of an idle thread. The session is reopened there; the chat is carried over.
    pub(crate) fn repoint_thread(&mut self, thread_index: usize, cwd: String) {
        let thread = &mut self.threads[thread_index];
        if thread.cwd == cwd {
            return;
        }
        if let Some(old_session) = thread.session_id.take() {
            self.session_to_thread.remove(&old_session);
            self.pool.forget_session(&old_session);
        }
        self.delta_tracker.forget_thread(&thread.id);
        thread.cwd = cwd;
        thread.items.push(ChatItem::Note("moved back to the main project folder".into()));
        self.carry_pending[thread_index] = thread.items.iter().any(|item| matches!(item, ChatItem::User(_)));
        self.open_session(thread_index);
        self.save();
    }
}
