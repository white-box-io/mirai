use super::*;

impl Pool {
    /// Every 2 s: read RAM/CPU, trim idle agents, freeze long-idle ones, stop the longest idle.
    pub(super) async fn idle_manager(self: Arc<Self>) {
        let mut previous_cpu: Vec<u64> = Vec::new();
        let mut previous_tick = Instant::now();
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let tick_ms = previous_tick.elapsed().as_millis().max(1) as f32;
            previous_tick = Instant::now();
            let agents = self.all_agents();
            previous_cpu.resize(agents.len(), 0);
            let process_idle = idle_time_per_process(&agents);
            let warm_pids = {
                let mut spares = self.spares.lock_recovering();
                spares.expire(Instant::now());
                let keeps_spare: Vec<usize> = (0..agents.len()).filter(|&agent_index| spares.has(agent_index)).collect();
                keeps_spare.into_iter().filter_map(|agent_index| agents[agent_index].locked_status().pid).collect::<std::collections::HashSet<u32>>()
            };
            self.keep_warm_accounts_running();
            let kept_pids: std::collections::HashSet<u32> = {
                let kept = self.kept_warm.lock_recovering().clone();
                kept.into_iter().filter(|&agent_index| agent_index < agents.len()).filter_map(|agent_index| agents[agent_index].locked_status().pid).collect()
            };
            for pid in &kept_pids {
                self.thaw_process(*pid);
            }
            let mut measured_pids = std::collections::HashSet::new();
            let mut to_freeze = std::collections::HashSet::new();
            let mut to_stop = std::collections::HashSet::new();
            for (agent_index, slot) in agents.iter().enumerate() {
                let pid = {
                    let status = slot.locked_status();
                    match (status.pid, status.state) {
                        (Some(pid), state) if state != AgentState::Down => pid,
                        _ => continue,
                    }
                };
                // A shared process is counted once, on its first agent. The OS call runs without the lock.
                let measured_usage = measured_pids.insert(pid).then(|| winproc::usage(pid));
                let keeps_process_warm = kept_pids.contains(&pid) || warm_pids.contains(&pid) || self.is_warm(agent_index);
                let decision = {
                    let mut status = slot.locked_status();
                    store_usage(&mut status, measured_usage, &mut previous_cpu[agent_index], tick_ms);
                    if status.pid != Some(pid) {
                        continue;
                    }
                    // Every agent in the process must be idle; freezing or stopping it affects them all.
                    // `None` means an agent of the process runs a turn (a permission prompt is part of
                    // a turn), so a busy process never gets here.
                    let Some(idle_for) = process_idle.get(&pid).copied().flatten() else { continue };
                    let burns_cpu_while_idle = idle_for > FREEZE_BUSY_IDLE_AFTER && status.cpu_percent > IDLE_CPU_LIMIT_PERCENT;
                    let action = idle_action(idle_for, burns_cpu_while_idle, kept_pids.contains(&pid), warm_pids.contains(&pid));
                    let trim_after = if status.used { TRIM_AFTER } else { TRIM_FRESH_AFTER };
                    let may_trim = status.state == AgentState::Ready && !status.trimmed && !keeps_process_warm && status.opening_sessions == 0;
                    (action, may_trim && idle_for > trim_after, status.state == AgentState::Ready)
                };
                let (action, should_trim, is_ready) = decision;
                if action == IdleAction::Stop {
                    to_stop.insert(pid);
                    continue;
                }
                if !is_ready {
                    continue;
                }
                if should_trim {
                    winproc::trim(pid);
                    slot.locked_status().trimmed = true;
                }
                if action == IdleAction::Freeze {
                    to_freeze.insert(pid);
                }
            }
            for pid in to_freeze.difference(&to_stop) {
                self.freeze_process(*pid);
            }
            for pid in to_stop {
                self.stop_process(pid).await;
            }
        }
    }

    /// Suspend counts stack, so a shared process is frozen once and all its agents marked.
    pub(super) fn freeze_process(&self, pid: u32) {
        let slots: Vec<Arc<AgentSlot>> = self.all_agents().into_iter().filter(|slot| slot.locked_status().pid == Some(pid)).collect();
        if slots.iter().any(|slot| slot.locked_status().state == AgentState::Frozen) {
            return;
        }
        winproc::freeze(pid);
        for slot in slots {
            let mut status = slot.locked_status();
            if status.state == AgentState::Ready {
                status.state = AgentState::Frozen;
                status.cpu_percent = 0.0;
            }
        }
    }

    /// A frozen process cannot exit; thaw it before a kill.
    pub(super) fn thaw_pid_only(&self, pid: u32) {
        winproc::thaw(pid);
    }

    pub(super) fn thaw_process(&self, pid: u32) {
        let slots: Vec<Arc<AgentSlot>> = self.all_agents().into_iter().filter(|slot| slot.locked_status().pid == Some(pid)).collect();
        if !slots.iter().any(|slot| slot.locked_status().state == AgentState::Frozen) {
            return;
        }
        winproc::thaw(pid);
        for slot in slots {
            let mut status = slot.locked_status();
            if status.state == AgentState::Frozen {
                status.state = AgentState::Ready;
            }
        }
    }

    pub fn totals(&self) -> PoolTotals {
        let mut totals = PoolTotals { warm: self.warm_count(), ..Default::default() };
        for slot in self.all_agents() {
            let status = slot.locked_status();
            totals.ram_bytes += status.usage.ram_bytes;
            totals.cpu_percent += status.cpu_percent;
            match status.state {
                AgentState::Ready => totals.ready += 1,
                AgentState::Busy => totals.busy += 1,
                AgentState::Frozen => totals.frozen += 1,
                AgentState::Down => totals.down += 1,
                AgentState::Starting => totals.starting += 1,
                AgentState::Stopped => totals.stopped += 1,
            }
        }
        totals
    }
}

fn store_usage(status: &mut AgentStatus, measured: Option<Usage>, previous_cpu_ms: &mut u64, tick_ms: f32) {
    let Some(usage) = measured else {
        status.usage = Usage::default();
        status.cpu_percent = 0.0;
        return;
    };
    let cpu_used = usage.cpu_time_ms.saturating_sub(*previous_cpu_ms);
    *previous_cpu_ms = usage.cpu_time_ms;
    status.cpu_percent = cpu_used as f32 / tick_ms * 100.0;
    status.peak_ram_bytes = status.peak_ram_bytes.max(usage.ram_bytes);
    status.usage = usage;
}
