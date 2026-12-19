use super::*;

/// Tries the connection lock a few times; true when the connection was found and killed (or there is none).
fn kill_connection_with_retry(slot: &AgentSlot) -> bool {
    for _attempt in 0..20 {
        if let Ok(connection) = slot.connection.try_read() {
            if let Some(connection) = connection.as_ref() {
                connection.kill();
            }
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

const QUOTA_LIMIT_MESSAGE: &str = "quota used up";

/// A limit learned from a real failed turn with a known reset time in the future. A good quota
/// reading does not clear it. Times are ISO UTC strings, so text order is time order.
fn failure_limit_still_holds(limit: &AccountLimit, now_iso: &str) -> bool {
    limit.message != QUOTA_LIMIT_MESSAGE && !limit.reset_at.is_empty() && limit.reset_at.as_str() > now_iso
}

impl Pool {
    /// Get a ready connection: start if stopped, thaw if frozen. Fails if the agent cannot start.
    pub async fn checkout(self: &Arc<Self>, agent_index: usize) -> Result<Arc<AcpConnection>> {
        self.activate(agent_index).await?;
        let slot = self.agent(agent_index);
        let connection = slot.connection.read().await.clone().context("agent is not ready yet")?;
        self.thaw_process(connection.pid);
        let mut status = slot.locked_status();
        status.state = AgentState::Busy;
        status.busy_turns += 1;
        status.trimmed = false;
        status.used = true;
        status.last_active = Instant::now();
        Ok(connection)
    }

    /// Ready connection without marking the agent busy (for opening sessions, model changes).
    pub async fn wake(self: &Arc<Self>, agent_index: usize) -> Result<Arc<AcpConnection>> {
        self.activate(agent_index).await?;
        let slot = self.agent(agent_index);
        let connection = slot.connection.read().await.clone().context("agent is not ready yet")?;
        self.thaw_process(connection.pid);
        let mut status = slot.locked_status();
        status.used = true;
        status.last_active = Instant::now();
        Ok(connection)
    }

    /// Stop and start the agent again (after a login, or when it misbehaves).
    pub async fn restart(self: &Arc<Self>, agent_index: usize) {
        let slot = self.agent(agent_index);
        slot.locked_status().quick_exits = 0;
        self.restarts.lock_recovering().reset(agent_index);
        self.spares.lock_recovering().reset_prepare_failures(agent_index);
        let connection = slot.connection.write().await.take();
        match connection {
            Some(connection) => {
                // A frozen (suspended) process can't exit, so it would stay Frozen with no connection
                // ("agent is not ready yet" on every task). Thaw it first, as stop does.
                self.thaw_pid_only(connection.pid);
                connection.kill(); // its exit triggers the normal restart
            }
            None if slot.locked_status().state == AgentState::Down => {
                let pool = self.clone();
                tokio::spawn(async move { pool.activate(agent_index).await });
            }
            None => {} // stopped: it starts fresh on first use
        }
    }

    pub fn limit_of(&self, agent_index: usize) -> Option<AccountLimit> {
        self.agent(agent_index).locked_status().limit.clone()
    }

    /// True when the account can take no work: at its limit, or hidden in Settings → Accounts.
    pub fn is_limited(&self, agent_index: usize) -> bool {
        self.limit_of(agent_index).is_some() || self.is_hidden(agent_index)
    }

    pub fn is_hidden(&self, agent_index: usize) -> bool {
        self.agent(agent_index).hidden.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_hidden(&self, agent_index: usize, hidden: bool) {
        self.agent(agent_index).hidden.store(hidden, std::sync::atomic::Ordering::Relaxed);
    }

    /// A failed turn that looks like a quota message marks the account limited.
    /// Returns true if it was a limit.
    pub fn note_failure(&self, agent_index: usize, failure: &str) -> bool {
        if !is_limit_message(failure) {
            return false;
        }
        let slot = self.agent(agent_index);
        let mut status = slot.locked_status();
        let known_reset = status.limit.as_ref().map(|limit| limit.reset_at.clone()).filter(|reset_at| !reset_at.is_empty());
        let reset_at = reset_from_limit_message(failure).or(known_reset).unwrap_or_default();
        status.limit = Some(AccountLimit { reset_at, message: failure.to_string() });
        status.last_limit_ping = Some(Instant::now());
        true
    }

    /// Stores a provider-reported quota. A full window marks the account limited until its reset;
    /// room again clears the limit.
    pub fn set_quota(&self, agent_index: usize, quota: crate::quota::Quota) {
        let slot = self.agent(agent_index);
        let mut status = slot.locked_status();
        if quota.reached {
            let reset_at = crate::quota::reset_iso(&quota).unwrap_or_default();
            status.limit = Some(AccountLimit { reset_at, message: QUOTA_LIMIT_MESSAGE.into() });
        } else if status.limit.as_ref().is_some_and(|limit| !failure_limit_still_holds(limit, &crate::settings::now_iso_utc())) {
            status.limit = None;
        }
        drop(status);
        crate::quota_cache::remember(&slot.spec.id, &quota);
        slot.locked_status().quota = Some(quota);
    }

    /// Codex and Kiro tell their quota; other providers do not.
    pub fn reports_quota(&self, agent_index: usize) -> bool {
        let spec = &self.agent(agent_index).spec;
        spec.protocol == crate::settings::Protocol::Codex || spec.provider == "kiro"
    }

    /// Asks the agent for its quota (Codex and Kiro). Wakes a frozen agent; skips agents that are down.
    pub async fn refresh_quota(self: &Arc<Self>, agent_index: usize) -> Result<Option<crate::quota::Quota>> {
        if !self.is_ready(agent_index) {
            return Ok(None);
        }
        let connection = self.wake(agent_index).await?;
        let quota = if self.agent(agent_index).spec.provider == "kiro" { connection.kiro_quota().await? } else { connection.quota().await? };
        if let Some(quota) = &quota {
            self.set_quota(agent_index, quota.clone());
        }
        Ok(quota)
    }

    pub fn clear_limit(&self, agent_index: usize) {
        self.agent(agent_index).locked_status().limit = None;
    }

    pub fn is_ready(&self, agent_index: usize) -> bool {
        matches!(self.agent(agent_index).locked_status().state, AgentState::Ready | AgentState::Busy | AgentState::Frozen)
    }

    /// Free for new work: running and idle, or stopped (it starts on use).
    pub fn is_idle(&self, agent_index: usize) -> bool {
        matches!(self.agent(agent_index).locked_status().state, AgentState::Ready | AgentState::Frozen | AgentState::Stopped)
    }

    pub fn is_down(&self, agent_index: usize) -> bool {
        self.agent(agent_index).locked_status().state == AgentState::Down
    }

    /// When Mirai quits: end every agent process now, including Antigravity ones running as other users.
    pub fn kill_all(&self) {
        for slot in self.all_agents() {
            if !kill_connection_with_retry(&slot) {
                if let Some(pid) = slot.locked_status().pid {
                    winproc::kill_tree(pid);
                }
            }
        }
    }

    pub async fn connection(&self, agent_index: usize) -> Option<Arc<AcpConnection>> {
        self.agent(agent_index).connection.read().await.clone()
    }

    pub fn release(&self, agent_index: usize) {
        let slot = self.agent(agent_index);
        let mut status = slot.locked_status();
        status.busy_turns = status.busy_turns.saturating_sub(1);
        if status.busy_turns == 0 && status.state == AgentState::Busy {
            status.state = AgentState::Ready;
        }
        status.last_active = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(message: &str, reset_at: &str) -> AccountLimit {
        AccountLimit { reset_at: reset_at.into(), message: message.into() }
    }

    #[::core::prelude::v1::test]
    fn failure_limit_holds_until_its_reset() {
        let failed = limit("usage limit reached", "2026-12-14T10:00:00Z");
        assert!(failure_limit_still_holds(&failed, "2026-12-13T10:00:00Z"));
        assert!(!failure_limit_still_holds(&failed, "2026-12-15T10:00:00Z"));
    }

    #[::core::prelude::v1::test]
    fn quota_limits_and_unknown_resets_clear_on_a_good_reading() {
        assert!(!failure_limit_still_holds(&limit(QUOTA_LIMIT_MESSAGE, "2026-12-14T10:00:00Z"), "2026-12-13T10:00:00Z"));
        assert!(!failure_limit_still_holds(&limit("usage limit reached", ""), "2026-12-13T10:00:00Z"));
    }
}
