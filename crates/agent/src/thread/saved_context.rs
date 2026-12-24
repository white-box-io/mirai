use super::*;

impl Thread {
    /// When a thread moves to a new session (other agent, restart, reopened app), the agent
    /// has no memory of it. This turns the earlier chat into context for the first prompt.
    pub fn carried_context(&self) -> Option<String> {
        let before_latest = &self.items[..self.items.len().saturating_sub(1)];
        // Chat before the last compaction is in its summary: start there.
        let start = before_latest.iter().rposition(|item| matches!(item, ChatItem::Compacted(_))).unwrap_or(0);
        let earlier: Vec<String> = before_latest[start..]
            .iter()
            .filter_map(|item| match item {
                ChatItem::User(text) if text == COMPACTED_USER_LABEL => None,
                ChatItem::User(text) => Some(format!("User: {text}")),
                ChatItem::Agent(text) | ChatItem::Cached { text, .. } => Some(format!("Assistant: {text}")),
                ChatItem::Compacted(summary) => Some(format!("Summary of the conversation before this point:\n{summary}")),
                ChatItem::Plan(plan) => Some(format!("Plan written for this task:\n{plan}")),
                _ => None,
            })
            .collect();
        if earlier.is_empty() {
            return None;
        }
        let mut transcript = earlier.join("\n\n");
        const MAX_CHARS: usize = 24_000;
        if transcript.len() > MAX_CHARS {
            let cut = transcript.char_indices().map(|(index, _)| index).find(|index| *index >= transcript.len() - MAX_CHARS).unwrap_or(0);
            transcript = format!("[earlier part cut]\n{}", &transcript[cut..]);
        }
        Some(format!("Earlier conversation in this thread (continue from it):\n\n{transcript}\n\n---\n\n"))
    }

    /// Text of the newest agent reply.
    pub fn last_reply(&self) -> String {
        let after_prompt = self.turn_prompt_index().map_or(0, |index| index + 1);
        self.items[after_prompt..]
            .iter()
            .rev()
            .filter_map(|item| match item {
                ChatItem::Agent(text) => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// True while a turn runs or waits for its session; a new message then joins `follow_ups`.
    pub fn is_busy(&self) -> bool {
        self.state == ThreadState::Running || self.queued_prompt.is_some()
    }

    /// A turn finished since you last had it open.
    pub fn is_unread(&self) -> bool {
        self.seen_turns.is_some_and(|seen| self.turns > seen) && !self.is_busy()
    }

    /// The waiting follow-ups as one message, and the list cleared. None when there are none.
    pub fn take_follow_ups(&mut self) -> Option<String> {
        if self.follow_ups.is_empty() {
            return None;
        }
        Some(std::mem::take(&mut self.follow_ups).join("\n\n"))
    }

    pub fn last_error(&self) -> Option<String> {
        match self.items.last() {
            Some(ChatItem::Error(text)) => Some(text.clone()),
            _ => None,
        }
    }

    /// "6:21 PM" today, "28 Nov, 6:21 PM" before, for a message you sent.
    pub fn sent_label(&self, index: usize) -> Option<String> {
        time_label(*self.sent_at.get(&index)?)
    }

    pub fn to_saved(&self, agent_id: &str) -> SavedThread {
        SavedThread {
            id: self.id.clone(),
            title: self.title.clone(),
            agent_id: agent_id.to_string(),
            model: self.wanted_model.clone().or_else(|| self.model.clone()),
            cwd: self.cwd.clone(),
            items: self.items.clone(),
            turns: self.turns,
            tool_calls: self.tool_calls,
            files_touched: self.files_touched.iter().cloned().collect(),
            changes: self.changes.clone(),
            review_notes: self.review_notes.clone(),
            archived: self.archived,
            pinned: self.pinned,
            group_id: self.group_id.clone(),
            seen_turns: self.seen_turns,
            owned_files: self.owned_files.clone(),
            review: self.review,
            route_override: self.route_override,
            parent_thread_id: self.parent_thread_id.clone(),
            started_by_task: self.started_by_task,
            access: Some(self.access),
            session_file: self.session_file.clone(),
            continue_from_file: self.continue_from_file.clone(),
            follow_ups: self.follow_ups.clone(),
            steered: self.steered.clone(),
            sent_at: self.sent_at.clone(),
            plan_mode: self.plan_mode.clone(),
            pr: self.pr.clone(),
            last_active_unix: unix_seconds(self.last_active_at),
        }
    }

    pub fn from_saved(saved: SavedThread, agent_index: usize) -> Self {
        let mut thread = Self::new(agent_index, saved.cwd);
        if !saved.id.is_empty() {
            thread.id = saved.id;
        }
        thread.title = saved.title;
        thread.wanted_model = saved.model;
        thread.items = saved.items;
        thread.turns = saved.turns;
        thread.tool_calls = saved.tool_calls;
        thread.files_touched = saved.files_touched.into_iter().collect();
        thread.changes = saved.changes;
        thread.review_notes = saved.review_notes;
        thread.archived = saved.archived;
        thread.pinned = saved.pinned;
        thread.group_id = saved.group_id.clone();
        thread.seen_turns = Some(saved.seen_turns.unwrap_or(saved.turns));
        thread.owned_files = saved.owned_files;
        thread.review = saved.review;
        thread.route_override = saved.route_override;
        thread.parent_thread_id = saved.parent_thread_id;
        thread.started_by_task = saved.started_by_task;
        let unsaved_access = if thread.started_by_you() { crate::access::AccessLevel::Ask } else { crate::access::AccessLevel::Full };
        thread.access = saved.access.unwrap_or(unsaved_access);
        thread.session_file = saved.session_file;
        thread.continue_from_file = saved.continue_from_file;
        thread.follow_ups = saved.follow_ups;
        thread.steered = saved.steered;
        thread.sent_at = saved.sent_at;
        thread.plan_mode = saved.plan_mode;
        thread.pr = saved.pr;
        if saved.last_active_unix > 0 {
            thread.last_active_at = std::time::UNIX_EPOCH + Duration::from_secs(saved.last_active_unix);
        }
        thread
    }
}
