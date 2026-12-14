use super::*;

impl Hub {
    /// Next account of the same provider that is up and not limited.
    pub(super) fn free_account_like(&self, agent_index: usize) -> Option<usize> {
        let provider = self.pool.agent(agent_index).spec.provider.clone();
        let count = self.pool.agent_count();
        (1..count).map(|step| (agent_index + step) % count).find(|candidate| {
            let spec = &self.pool.agent(*candidate).spec;
            !spec.terminal_only && spec.provider == provider && self.pool.is_idle(*candidate) && !self.pool.is_limited(*candidate)
        })
    }

    /// A turn hit a usage limit: move the thread to a free account of the same provider and retry.
    pub(super) fn retry_on_free_account(&mut self, thread_index: usize) {
        let thread = &self.threads[thread_index];
        let Some(prompt) = thread.items.iter().rev().find_map(|item| match item {
            ChatItem::User(text) => Some(text.clone()),
            _ => None,
        }) else {
            return;
        };
        let Some(next_agent) = self.free_account_like(thread.agent_index) else {
            self.threads[thread_index].items.push(ChatItem::Note("limit hit; no free account of this provider left".into()));
            return;
        };
        self.move_thread(thread_index, next_agent);
        let next_name = self.pool.agent(next_agent).spec.id.clone();
        self.threads[thread_index].items.push(ChatItem::Note(format!("limit hit → retrying on {next_name}")));
        self.submit(thread_index, prompt);
    }

    pub(super) fn count_turn(&mut self, agent_index: usize) {
        let agent_id = self.pool.agent(agent_index).spec.id.clone();
        let today = today();
        let entry = self.turns_today.entry(agent_id).or_insert_with(|| (today.clone(), 0));
        if entry.0 != today {
            *entry = (today, 0);
        }
        entry.1 += 1;
    }

    pub fn turns_today_of(&self, agent_index: usize) -> u32 {
        let today = today();
        self.turns_today.get(&self.pool.agent(agent_index).spec.id).filter(|(day, _)| *day == today).map(|(_, count)| *count).unwrap_or(0)
    }

    /// Quota used, 0–100, where the provider reports it (Codex). None = unknown.
    pub(crate) fn quota_used(&self, agent_index: usize) -> Option<f32> {
        let slot = self.pool.agent(agent_index);
        let status = slot.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let quota = status.quota.as_ref()?;
        [&quota.primary, &quota.secondary].into_iter().flatten().map(|window| window.used_percent).reduce(f32::max)
    }

    /// Nearly used up (95%+): treated like a limit when picking, so work starts where there is room.
    pub(crate) fn nearly_out(&self, agent_index: usize) -> bool {
        self.quota_used(agent_index).is_some_and(|used| used >= 95.0)
    }

    /// The best account to give work to: not limited or nearly out, not down, no running thread; then the most
    /// quota left (in 10% steps), ready before frozen, fewest turns today. `wanted` is "auto", a provider or None.
    /// Auto pick never chooses Antigravity: its accounts are used only when asked for by name or provider.
    pub fn pick_agent(&self, wanted: Option<&str>) -> Option<usize> {
        let wanted = wanted.filter(|wanted| !wanted.is_empty() && *wanted != "auto");
        let busy: Vec<usize> = self.threads.iter().filter(|thread| thread.state == ThreadState::Running).map(|thread| thread.agent_index).collect();
        let recent_scores = agent::turn_log::week_scores_by_agent();
        (0..self.pool.agent_count())
            .filter(|agent_index| !self.pool.agent(*agent_index).spec.terminal_only)
            .filter(|agent_index| match wanted {
                Some(provider) => self.pool.agent(*agent_index).spec.provider.eq_ignore_ascii_case(provider),
                None => !is_antigravity(&self.pool.agent(*agent_index).spec),
            })
            .filter(|agent_index| self.pool.is_idle(*agent_index) && !self.pool.is_limited(*agent_index) && !self.nearly_out(*agent_index) && !busy.contains(agent_index))
            .min_by_key(|agent_index| {
                let frozen = self.pool.agent(*agent_index).status.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).state == AgentState::Frozen;
                let quota_step = self.quota_used(*agent_index).map(|used| (used / 10.0) as u32).unwrap_or(0);
                let limited_turns = recent_scores.get(&self.pool.agent(*agent_index).spec.id).map(|score| score.limited_turns).unwrap_or(0);
                (limited_turns, quota_step, frozen, self.turns_today_of(*agent_index))
            })
    }
}
