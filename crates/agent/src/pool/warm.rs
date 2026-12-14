use super::*;

impl Pool {
    /// Sets which agents keep a spare session for `cwd` (empty list = feature off) and prepares the missing spares.
    pub fn set_warm(self: &Arc<Self>, agents: Vec<usize>, cwd: String) {
        let mut agents = agents;
        agents.dedup();
        agents.truncate(MAX_WARM_AGENTS);
        let wanted = WarmConfig { agents, cwd };
        {
            let mut warm = self.warm.lock_recovering();
            if *warm == wanted {
                return;
            }
            let mut spares = self.spares.lock_recovering();
            let kept = self.kept_warm.lock_recovering();
            for old_agent in warm.agents.iter().filter(|old_agent| !wanted.agents.contains(old_agent) && !kept.contains(old_agent)) {
                spares.drop_agent(*old_agent);
            }
            *warm = wanted.clone();
        }
        for agent_index in wanted.agents {
            self.spares.lock_recovering().reset_prepare_failures(agent_index);
            self.prepare_spare(agent_index);
        }
    }

    /// Sets the accounts with "Keep warm". They work whether or not "Keep agents ready" is on.
    pub fn set_kept_warm(self: &Arc<Self>, agents: Vec<usize>) {
        let wanted: std::collections::HashSet<usize> = agents.into_iter().collect();
        let dropped: Vec<usize> = {
            let mut kept = self.kept_warm.lock_recovering();
            if *kept == wanted {
                return;
            }
            let dropped = kept.difference(&wanted).copied().collect();
            *kept = wanted;
            dropped
        };
        let mut restarts = self.restarts.lock_recovering();
        for agent_index in dropped {
            restarts.reset(agent_index);
            if !self.warm.lock_recovering().agents.contains(&agent_index) {
                self.spares.lock_recovering().drop_agent(agent_index);
            }
        }
    }

    pub(super) fn is_kept_warm(&self, agent_index: usize) -> bool {
        self.kept_warm.lock_recovering().contains(&agent_index)
    }

    /// Kept warm, or one of the accounts the pool keeps a spare session on.
    pub fn is_warm(&self, agent_index: usize) -> bool {
        self.is_kept_warm(agent_index) || self.warm.lock_recovering().agents.contains(&agent_index)
    }

    /// Starts kept-warm accounts that are not running (with backoff, three tries) and keeps their spare ready.
    pub(super) fn keep_warm_accounts_running(self: &Arc<Self>) {
        let kept: Vec<usize> = self.kept_warm.lock_recovering().iter().copied().collect();
        for agent_index in kept {
            if agent_index >= self.agent_count() || self.is_hidden(agent_index) {
                continue;
            }
            let (state, stable, gave_up) = {
                let status = self.agent(agent_index).locked_status().clone();
                (status.state, is_stable(&status), status.quick_exits >= MAX_QUICK_EXITS)
            };
            match state {
                AgentState::Ready | AgentState::Busy | AgentState::Frozen => {
                    if stable {
                        self.restarts.lock_recovering().reset(agent_index);
                    }
                    self.prepare_spare(agent_index);
                }
                AgentState::Starting => {}
                AgentState::Down if gave_up => {}
                AgentState::Stopped | AgentState::Down => {
                    if !self.restarts.lock_recovering().begin_attempt(agent_index, Instant::now()) {
                        continue;
                    }
                    let pool = self.clone();
                    tokio::spawn(async move {
                        let _ = pool.activate(agent_index).await;
                    });
                }
            }
        }
    }

    /// Creates the next spare in the background. Starts the agent's process when it is not running.
    pub(super) fn prepare_spare(self: &Arc<Self>, agent_index: usize) {
        let cwd = self.warm.lock_recovering().cwd.clone();
        if cwd.is_empty() || !self.is_warm(agent_index) || self.is_limited(agent_index) || self.is_down(agent_index) {
            return;
        }
        if !self.spares.lock_recovering().begin_prepare(agent_index, &cwd, Instant::now()) {
            return;
        }
        let pool = self.clone();
        tokio::spawn(async move {
            let placeholder = crate::spares::new_placeholder();
            let caller = crate::mcp_router::MiraiCaller::thread(&placeholder, true);
            let created = pool.create_session(agent_index, &cwd, &caller).await;
            let mut spares = pool.spares.lock_recovering();
            spares.end_prepare(agent_index);
            match created {
                Ok((connection, info)) => {
                    spares.put(agent_index, SpareSession { cwd, pid: connection.pid, info, created: Instant::now(), placeholder });
                }
                Err(error) => {
                    let failures = spares.record_prepare_failure(agent_index, Instant::now());
                    let account = &pool.agent(agent_index).spec.id;
                    let outcome = if failures >= crate::spares::MAX_PREPARE_FAILURES { "giving up" } else { "will retry later" };
                    eprintln!("mirai: spare session for {account} failed ({failures} in a row, {outcome}): {error}");
                }
            }
        });
    }
}
