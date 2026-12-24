use super::*;

impl Thread {
    pub fn start_turn(&mut self, prompt: &str) {
        let keeps_given_title = self.continue_from_file.is_some();
        if !keeps_given_title && !self.items.iter().any(|item| matches!(item, ChatItem::User(_))) {
            self.title = title_from_prompt(prompt);
        }
        self.turn_first_item = self.items.len();
        self.sent_at.insert(self.items.len(), unix_seconds(std::time::SystemTime::now()));
        self.items.push(ChatItem::User(prompt.to_string()));
        self.state = ThreadState::Running;
        self.steering = false;
        self.turn_generation += 1;
        self.turn_reads = ReadStats::starting_at(self.tool_calls);
        self.turn_edited.clear();
        self.turn_started = Some(Instant::now());
        self.last_activity = Instant::now();
        self.last_active_at = std::time::SystemTime::now();
        self.stall_warned = false;
        // Small margin: file times can round down a little.
        self.turn_started_at = Some(std::time::SystemTime::now() - Duration::from_secs(1));
        self.first_reply = None;
        self.turns += 1;
        self.scroll_from_bottom = 0;
    }

    pub fn finish_turn(&mut self, failure: Option<String>) {
        self.last_turn = self.turn_started.take().map(|started| started.elapsed());
        self.remember_shell_writes();
        self.pending_permission = None;
        match failure {
            Some(message) => {
                self.items.push(ChatItem::Error(message));
                self.state = ThreadState::Failed;
            }
            None => self.state = ThreadState::Idle,
        }
    }

    pub(super) fn remember_shell_writes(&mut self) {
        let Some(since) = self.turn_started_at.take() else { return };
        let commands: Vec<String> = self.items[self.turn_first_item.min(self.items.len())..]
            .iter()
            .filter_map(|item| match item {
                ChatItem::Tool { kind, title, .. } if kind == "execute" => Some(title.clone()),
                _ => None,
            })
            .collect();
        for path in crate::shell_writes::files_written_by_commands(&self.cwd, since, &commands) {
            self.feed_brain(project_brain::feed::Action::Edit, &path);
            self.files_touched.insert(normalize_path(&path));
        }
    }

    /// Apply one ACP `session/update`.
    pub fn apply_update(&mut self, update: &Value) {
        self.last_activity = Instant::now();
        self.last_active_at = std::time::SystemTime::now();
        let kind =update.get("sessionUpdate").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "agent_message_chunk" => self.append_text(update, false),
            "agent_thought_chunk" => self.append_text(update, true),
            // Only sent when an old session is loaded: its history is replayed, your messages included.
            "user_message_chunk" => self.append_user_text(update),
            "tool_call" => self.add_tool_call(update),
            "tool_call_update" => self.update_tool_call(update),
            "usage_update" => self.read_usage(update),
            "config_option_update" => self.read_model_option(update),
            "plan" => self.read_plan(update),
            "current_mode_update" => self.read_current_mode(update),
            _ => {}
        }
    }

    /// Fill thread fields from session info (at session start and resume).
    pub fn apply_session_info(&mut self, info: &crate::acp::SessionInfo) {
        self.commands = info.commands.clone();
        if !info.model_notes.is_empty() {
            self.model_notes = info.model_notes.clone();
        }
        if info.modes.is_empty() {
            return; // a reloaded session without lists keeps the known ones
        }
        self.modes = info.modes.clone();
        self.current_mode = info.current_mode.clone();
        self.mode_config_id = info.mode_config_id.clone();
    }

    pub(super) fn append_user_text(&mut self, update: &Value) {
        let text = update.pointer("/content/text").and_then(Value::as_str).unwrap_or_default();
        if text.is_empty() {
            return;
        }
        match self.items.last_mut() {
            Some(ChatItem::User(existing)) => existing.push_str(text),
            _ => self.items.push(ChatItem::User(text.to_string())),
        }
    }

    pub(super) fn append_text(&mut self, update: &Value, is_thought: bool) {
        let text = update.pointer("/content/text").and_then(Value::as_str).unwrap_or_default();
        if text.is_empty() {
            return;
        }
        if self.first_reply.is_none() {
            self.first_reply = self.turn_started.map(|started| started.elapsed());
            if self.turn_started.is_some() {
                crate::sounds::play(crate::sounds::Sound::ReplyStarted);
            }
        }
        match (self.items.last_mut(), is_thought) {
            (Some(ChatItem::Agent(existing)), false) | (Some(ChatItem::Thought(existing)), true) => existing.push_str(text),
            (_, false) => self.items.push(ChatItem::Agent(text.to_string())),
            (_, true) => self.items.push(ChatItem::Thought(text.to_string())),
        }
    }

    pub(super) fn add_tool_call(&mut self, update: &Value) {
        self.tool_calls += 1;
        let text_of = |key: &str| update.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        self.remember_files(update);
        self.note_research_line(&text_of("kind"), &text_of("title"));
        self.items.push(ChatItem::Tool {
            id: text_of("toolCallId"),
            title: text_of("title"),
            kind: text_of("kind"),
            status: update.get("status").and_then(Value::as_str).unwrap_or("pending").to_string(),
            details: super::tool_details::details_of(update),
        });
    }

    pub(super) fn update_tool_call(&mut self, update: &Value) {
        let id = update.get("toolCallId").and_then(Value::as_str).unwrap_or_default();
        self.remember_files(update);
        let new_status = update.get("status").and_then(Value::as_str);
        let new_title = update.get("title").and_then(Value::as_str);
        for item in self.items.iter_mut().rev() {
            if let ChatItem::Tool { id: item_id, status, title, details, .. } = item {
                if item_id == id {
                    details.merge_update(update);
                    if let Some(new_status) = new_status {
                        *status = new_status.to_string();
                    }
                    if let Some(new_title) = new_title {
                        *title = new_title.to_string();
                    }
                    break;
                }
            }
        }
    }

    pub(super) fn read_plan(&mut self, update: &Value) {
        let Some(entries) = update.get("entries").and_then(Value::as_array) else { return };
        self.plan = entries
            .iter()
            .map(|entry| {
                let text_of = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
                (text_of("content"), text_of("status"))
            })
            .collect();
    }

    /// A `current_mode_update` session update: the adapter changed modes.
    pub(super) fn read_current_mode(&mut self, update: &Value) {
        let keeps_plan_first = self.current_mode.as_deref() == Some(PLAN_FIRST_MODE_ID);
        if let Some(mode_id) = update.get("currentModeId").and_then(Value::as_str).filter(|_| !keeps_plan_first) {
            self.current_mode = Some(mode_id.to_string());
        }
    }

    pub(super) fn remember_files(&mut self, update: &Value) {
        // A tool call may send its diff both when it starts and when it ends: count it once.
        let tool_call_id = update.get("toolCallId").and_then(Value::as_str).unwrap_or_default().to_string();
        let found = update.get("content").map(crate::changes::changes_in_tool_content).unwrap_or_default();
        if !found.is_empty() && self.diffed_tool_calls.insert(tool_call_id.clone()) {
            for mut change in found {
                self.feed_brain(project_brain::feed::Action::Edit, &change.path);
                change.path = normalize_path(&change.path);
                self.files_touched.insert(change.path.clone());
                crate::changes::record(&mut self.changes, change);
            }
        }
        let tool_kind = update.get("kind").and_then(Value::as_str).map(String::from).or_else(|| self.tool_kind_of(update));
        // Codex and other shell-first agents read files with commands, which name no locations.
        if tool_kind.as_deref() == Some("execute") {
            let command = tool_details::input_text(update);
            let command = if command.trim().is_empty() { update.get("title").and_then(Value::as_str).unwrap_or_default().to_string() } else { command };
            let paths = crate::shell_reads::files_read_by_command(&self.cwd, &command);
            if !paths.is_empty() {
                let locations: Vec<Value> = paths.into_iter().map(|path| Value::Object([("path".to_string(), Value::String(path))].into_iter().collect())).collect();
                self.count_read(&tool_call_id, &locations);
            }
        }
        let Some(locations) = update.get("locations").and_then(Value::as_array) else { return };
        // A read or search names files too; only tools that can change files count them as touched.
        if tool_kind.as_deref().is_some_and(|kind| matches!(kind, "read" | "search" | "fetch" | "think")) {
            if tool_kind.as_deref() == Some("read") {
                self.count_read(&tool_call_id, locations);
            }
            return;
        }
        for location in locations {
            if let Some(path) = location.get("path").and_then(Value::as_str) {
                if self.turn_reads.first_edit(&tool_call_id, path) {
                    self.feed_brain(project_brain::feed::Action::Edit, path);
                }
                let normalized = normalize_path(path);
                if !self.turn_edited.contains(&normalized) {
                    self.turn_edited.push(normalized.clone());
                }
                self.files_touched.insert(normalized);
                live_edits::record(std::path::Path::new(path), &self.agent_label);
            }
        }
    }

    /// A read tool call: counted once per id, each file stamped so an unchanged re-read shows in the turn log.
    fn count_read(&mut self, tool_call_id: &str, locations: &[Value]) {
        self.turn_reads.count_call(tool_call_id);
        if locations.is_empty() || !self.turn_reads.first_files(tool_call_id) {
            return;
        }
        for location in locations {
            let Some(path) = location.get("path").and_then(Value::as_str) else { continue };
            let line = location.get("line").and_then(Value::as_u64).unwrap_or(0);
            let stamp = super::file_stamp(std::path::Path::new(path));
            let reread = self.turn_reads.note_file(normalize_path(path), line, stamp);
            let action = if reread { project_brain::feed::Action::Reread } else { project_brain::feed::Action::Read };
            self.feed_brain(action, path);
        }
    }

    /// Tells the project's brain what this thread's agent just did with a file. Never blocks.
    fn feed_brain(&self, action: project_brain::feed::Action, path: &str) {
        if !crate::context_prefs::brain_enabled() {
            return;
        }
        crate::brain_cards::ensure_started();
        let agent = if self.agent_label.is_empty() { "agent" } else { self.agent_label.as_str() };
        project_brain::feed::send(&self.cwd, &self.id, agent, action, path);
    }

    /// The kind of an earlier tool call, for updates that only carry its id.
    pub(super) fn tool_kind_of(&self, update: &Value) -> Option<String> {
        let tool_call_id = update.get("toolCallId").and_then(Value::as_str)?;
        self.items.iter().rev().find_map(|item| match item {
            ChatItem::Tool { id, kind, .. } if id == tool_call_id => Some(kind.clone()),
            _ => None,
        })
    }

    /// The agent reports which model it really uses now.
    pub(super) fn read_model_option(&mut self, update: &Value) {
        let Some(options) = update.get("configOptions").and_then(Value::as_array) else { return };
        let model = options
            .iter()
            .find(|option| option.get("id").and_then(Value::as_str) == Some("model"))
            .and_then(|option| option.get("currentValue").and_then(Value::as_str));
        if let Some(model) = model {
            let matches_picked = self.wanted_model.as_deref().is_some_and(|wanted| wanted.starts_with(model));
            self.model = Some(if matches_picked { self.wanted_model.clone().unwrap_or_default() } else { model.to_string() });
        }
    }

    pub(super) fn read_usage(&mut self, update: &Value) {
        self.context.used_tokens = update.get("used").and_then(Value::as_u64).or(self.context.used_tokens);
        self.context.window_tokens = update.get("size").and_then(Value::as_u64).or(self.context.window_tokens);
        if let Some(cost) = update.get("cost") {
            let amount = cost.get("amount").and_then(Value::as_f64).unwrap_or_default();
            let currency = cost.get("currency").and_then(Value::as_str).unwrap_or("");
            self.context.cost = Some(format!("{amount:.4} {currency}"));
        }
    }

    pub fn running_for(&self) -> Option<Duration> {
        self.turn_started.map(|started| started.elapsed())
    }
}
