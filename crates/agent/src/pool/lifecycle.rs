use super::*;

/// Why restarting stopped, with the agent's last output line. `Pool::restart` is the retry.
fn stopped_restarting_message(last_output: Option<&str>) -> String {
    let reason = "stopped restarting: it exits right after starting (signed out?)";
    match last_output.map(str::trim).filter(|line| !line.is_empty()) {
        Some(line) => format!("{reason}. Last output: {line}"),
        None => reason.to_string(),
    }
}

impl Pool {
    /// Makes sure the agent runs: starts a stopped one, waits for one that is starting.
    /// A down agent (its start failed) is tried once more.
    pub async fn activate(self: &Arc<Self>, agent_index: usize) -> Result<()> {
        let waited_since = Instant::now();
        let slot = self.agent(agent_index);
        loop {
            let state_changed = slot.state_changed.notified();
            tokio::pin!(state_changed);
            state_changed.as_mut().enable();
            let state = {
                let mut status = slot.locked_status();
                let state = status.state;
                if matches!(state, AgentState::Stopped | AgentState::Down) {
                    status.state = AgentState::Starting;
                }
                state
            };
            match state {
                AgentState::Stopped | AgentState::Down => return self.start_in_own_task(agent_index).await,
                AgentState::Starting => {
                    let Some(remaining) = START_WAIT.checked_sub(waited_since.elapsed()) else {
                        anyhow::bail!("{} is still starting", slot.spec.id);
                    };
                    let _ = tokio::time::timeout(remaining, state_changed).await;
                }
                AgentState::Ready | AgentState::Busy | AgentState::Frozen => return Ok(()),
            }
        }
    }

    /// The start runs in its own task, so a caller that gives up (timeout, cancelled turn) cannot leave the agent `Starting`.
    async fn start_in_own_task(self: &Arc<Self>, agent_index: usize) -> Result<()> {
        let pool = self.clone();
        let start = tokio::spawn(async move { pool.start_agent(agent_index).await });
        if start.await.is_err() {
            self.mark_down(agent_index, "start task failed");
        }
        let slot = self.agent(agent_index);
        let status = slot.locked_status();
        if status.state == AgentState::Down {
            anyhow::bail!("{} did not start: {}", slot.spec.id, status.recent_logs.back().cloned().unwrap_or_default());
        }
        Ok(())
    }

    /// Stops the agent's process now. Shared OpenCode accounts stop together (one process).
    pub async fn stop(&self, agent_index: usize) {
        let Some(pid) = self.agent(agent_index).locked_status().pid else { return };
        self.stop_process(pid).await;
    }

    pub(super) async fn stop_process(&self, pid: u32) {
        let slots: Vec<(usize, Arc<AgentSlot>)> = self.all_agents().into_iter().enumerate().filter(|(_, slot)| slot.locked_status().pid == Some(pid)).collect();
        let mut connection = None;
        for (agent_index, slot) in &slots {
            {
                let mut status = slot.locked_status();
                status.state = AgentState::Stopped;
                status.pid = None;
                status.usage = Usage::default();
                status.cpu_percent = 0.0;
            }
            slot.announce_state_change();
            self.spares.lock_recovering().drop_agent(*agent_index);
            self.drop_routes_of(*agent_index);
            connection = slot.connection.write().await.take().or(connection);
            // The hub drops this agent's sessions; the next message opens a new one and carries the chat over.
            let _ = self.events.send(PoolEvent { agent_index: *agent_index, event: AgentEvent::Exited });
        }
        if let Some(group) = &self.shared {
            let mut shared = group.connection.lock().await;
            if shared.as_ref().is_some_and(|shared| shared.pid == pid) {
                *shared = None;
            }
        }
        if let Some(connection) = connection {
            self.thaw_pid_only(pid);
            connection.kill();
        }
    }

    /// Boxed because a restart calls this again from inside the agent's own event loop.
    pub(super) fn start_agent(self: Arc<Self>, agent_index: usize) -> BoxedTask {
        Box::pin(async move {
            let _start_turn = self.start_gate.clone().acquire_owned().await;
            self.start_agent_inner(agent_index).await
        })
    }

    pub(super) async fn start_agent_inner(self: Arc<Self>, agent_index: usize) {
        if let Some(group) = self.shared_group_of(agent_index) {
            return self.start_shared_member(agent_index, group).await;
        }
        let slot = self.agent(agent_index);
        set_state(&slot, AgentState::Starting);
        let started_at = Instant::now();
        let (agent_events, mut agent_event_stream) = mpsc::unbounded_channel();

        let connection = match AcpConnection::spawn(&slot.spec, agent_events).await {
            Ok(connection) => Arc::new(connection),
            Err(error) => return self.mark_down(agent_index, &error.to_string()),
        };
        if let Some(job) = &self.job {
            job.adopt(connection.pid);
        }
        slot.locked_status().pid = Some(connection.pid);

        let pool = self.clone();
        let process_id = connection.pid;
        tokio::spawn(async move {
            while let Some(event) = agent_event_stream.recv().await {
                pool.on_agent_event(agent_index, event, process_id).await;
            }
        });

        if let Err(error) = connection.initialize().await {
            return self.mark_down(agent_index, &format!("initialize failed: {error}"));
        }
        *slot.connection.write().await = Some(connection);
        mark_ready(&slot, started_at);
        self.read_quota_once_ready(agent_index);
    }

    /// A Codex account only reports quota after a turn; ask once when it comes up so the card has a number.
    fn read_quota_once_ready(self: &Arc<Self>, agent_index: usize) {
        if !self.reports_quota(agent_index) {
            return;
        }
        let pool = self.clone();
        tokio::spawn(async move {
            let _ = pool.refresh_quota(agent_index).await;
        });
    }

    /// The first member to start spawns the shared process; the others join it.
    pub(super) async fn start_shared_member(self: Arc<Self>, agent_index: usize, group: Arc<SharedGroup>) {
        let slot = self.agent(agent_index);
        set_state(&slot, AgentState::Starting);
        let started_at = Instant::now();
        let mut shared = group.connection.lock().await;
        let connection = match shared.clone() {
            Some(connection) => connection,
            None => match self.spawn_shared(&group).await {
                Ok(connection) => {
                    *shared = Some(connection.clone());
                    connection
                }
                Err(error) => return self.mark_down(agent_index, &error.to_string()),
            },
        };
        drop(shared);
        slot.locked_status().pid = Some(connection.pid);
        *slot.connection.write().await = Some(connection);
        mark_ready(&slot, started_at);
    }

    pub(super) async fn spawn_shared(self: &Arc<Self>, group: &Arc<SharedGroup>) -> Result<Arc<AcpConnection>> {
        let spawn_started = Instant::now();
        let (agent_events, mut agent_event_stream) = mpsc::unbounded_channel();
        let connection = Arc::new(AcpConnection::spawn(&group.spec, agent_events).await?);
        if let Some(job) = &self.job {
            job.adopt(connection.pid);
        }
        let pool = self.clone();
        let group_for_events = group.clone();
        let process_id = connection.pid;
        tokio::spawn(async move {
            while let Some(event) = agent_event_stream.recv().await {
                match &event {
                    AgentEvent::SessionUpdate { session_id, .. }
                    | AgentEvent::PermissionRequest { session_id, .. }
                    | AgentEvent::UsageUpdate { session_id, .. }
                    | AgentEvent::PlanUpdate { session_id, .. }
                    | AgentEvent::CommandsUpdate { session_id, .. } => {
                        let target = pool.live_route_target(session_id, &group_for_events);
                        pool.on_agent_event(target, event, process_id).await;
                    }
                    _ => {
                        if matches!(event, AgentEvent::Exited) {
                            *group_for_events.connection.lock().await = None;
                        }
                        for &member in &group_for_events.members {
                            pool.on_agent_event(member, event.clone(), process_id).await;
                        }
                    }
                }
            }
        });
        if let Err(error) = connection.initialize().await {
            connection.kill();
            anyhow::bail!("initialize failed: {error}");
        }
        crate::timing::log("spawn_to_initialize", spawn_started, "-", &group.spec.id);
        Ok(connection)
    }

    /// The account a shared-process event belongs to. A route to an account that is not running
    /// is replaced by a live member of the group.
    fn live_route_target(&self, session_id: &str, group: &SharedGroup) -> usize {
        let routed = self.routes.lock_recovering().get(session_id).copied();
        match routed {
            Some(agent_index) if self.is_ready(agent_index) => agent_index,
            _ => group.members.iter().copied().find(|&member| self.is_ready(member)).or(routed).unwrap_or(group.members[0]),
        }
    }

    /// Forgets the session routes of an account whose process ended.
    pub(super) fn drop_routes_of(&self, agent_index: usize) {
        self.routes.lock_recovering().retain(|_, routed| *routed != agent_index);
    }

    /// `source_pid`: the process that sent the event. An exit of an older process is ignored once
    /// the slot runs another one (after a stop or restart).
    pub(super) async fn on_agent_event(self: &Arc<Self>, agent_index: usize, event: AgentEvent, source_pid: u32) {
        let slot = self.agent(agent_index);
        if matches!(event, AgentEvent::Exited) && !is_current_process(&slot, source_pid) {
            return;
        }
        match &event {
            AgentEvent::Log(line) => {
                if line.starts_with("mirai: ") {
                    eprintln!("{line} (agent {})", slot.spec.id);
                }
                let mut status = slot.locked_status();
                status.recent_logs.push_back(line.clone());
                if status.recent_logs.len() > KEPT_LOG_LINES {
                    status.recent_logs.pop_front();
                }
            }
            AgentEvent::Exited if slot.locked_status().state == AgentState::Stopped => {
                self.spares.lock_recovering().drop_agent(agent_index);
                self.drop_routes_of(agent_index);
                *slot.connection.write().await = None;
            }
            AgentEvent::Exited => {
                self.spares.lock_recovering().drop_agent(agent_index);
                self.drop_routes_of(agent_index);
                *slot.connection.write().await = None;
                let last_output = slot.locked_status().recent_logs.back().cloned();
                self.mark_down(agent_index, "agent exited");
                let restart = note_exit(&mut slot.locked_status());
                if !restart {
                    self.mark_down(agent_index, &stopped_restarting_message(last_output.as_deref()));
                    let _ = self.events.send(PoolEvent { agent_index, event });
                    return;
                }
                let pool = self.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(RESTART_DELAY).await;
                    pool.agent(agent_index).locked_status().restarts += 1;
                    pool.start_agent(agent_index).await;
                });
            }
            AgentEvent::SessionUpdate { .. }
            | AgentEvent::PermissionRequest { .. }
            | AgentEvent::UsageUpdate { .. }
            | AgentEvent::PlanUpdate { .. }
            | AgentEvent::CommandsUpdate { .. } => {
                slot.locked_status().last_active = Instant::now();
            }
            AgentEvent::Quota(quota) => self.set_quota(agent_index, quota.clone()),
        }
        let _ = self.events.send(PoolEvent { agent_index, event });
    }

    pub(super) fn mark_down(&self, agent_index: usize, reason: &str) {
        let slot = self.agent(agent_index);
        let mut status = slot.locked_status();
        status.state = AgentState::Down;
        status.recent_logs.push_back(reason.to_string());
        drop(status);
        slot.announce_state_change();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn stopped_restarting_message_carries_the_last_output() {
        let message = stopped_restarting_message(Some("  error: not logged in  "));
        assert!(message.contains("stopped restarting"));
        assert!(message.ends_with("Last output: error: not logged in"));
        assert!(!stopped_restarting_message(None).contains("Last output"));
        assert!(!stopped_restarting_message(Some("   ")).contains("Last output"));
    }
}
