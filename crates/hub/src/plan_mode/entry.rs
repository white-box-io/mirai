//! Choosing plan-first in the mode picker, and starting research on the next send.

use super::*;
use agent::acp::SessionMode;

fn plan_first_mode() -> SessionMode {
    SessionMode {
        id: PLAN_FIRST_MODE_ID.into(),
        name: "Plan first".into(),
        description: "Research read-only, propose a roadmap, run it after you approve.".into(),
    }
}

/// Adds the Mirai-side mode to a thread's list (once), and keeps it selected on a thread that is in plan-first.
pub(crate) fn with_plan_first_mode(thread: &mut Thread) {
    if !thread.modes.iter().any(|mode| mode.id == PLAN_FIRST_MODE_ID) {
        thread.modes.push(plan_first_mode());
    }
    if thread.plan_mode.is_some() {
        thread.current_mode = Some(PLAN_FIRST_MODE_ID.into());
    }
}

/// After the saved threads load: their mode list, their picked mode and their step statuses.
pub(crate) fn prepare_loaded_threads(threads: &mut [Thread]) {
    threads.iter_mut().for_each(with_plan_first_mode);
    super::recompute_all(threads);
}

/// The mode the agent itself offers for read-only work, if any.
pub(super) fn agent_read_only_mode(thread: &Thread, is_mirai_agent: bool) -> Option<String> {
    if is_mirai_agent {
        return Some("read-only".into());
    }
    thread.modes.iter().map(|mode| mode.id.as_str()).find(|id| matches!(*id, "plan" | "read-only" | "readonly" | "read_only")).map(String::from)
}

impl Hub {
    pub(crate) fn is_plan_first_mode(mode_id: &str) -> bool {
        mode_id == PLAN_FIRST_MODE_ID
    }

    /// The picker chose plan-first: nothing goes to the agent; research starts with the next message.
    pub(crate) fn select_plan_first(&mut self, thread_id: &str) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return error("no such thread") };
        let thread = &mut self.threads[thread_index];
        if thread.plan_mode.is_none() {
            let agents_own_mode = thread.current_mode.clone().filter(|mode| mode != PLAN_FIRST_MODE_ID);
            thread.plan_mode = Some(PlanModeState { restore_mode: agents_own_mode, ..PlanModeState::default() });
        }
        thread.current_mode = Some(PLAN_FIRST_MODE_ID.into());
        self.save();
        json!({ "threadId": thread_id, "mode": PLAN_FIRST_MODE_ID })
    }

    /// Another mode was picked: plan-first ends. Whatever the agent's own mode was, the picked one now applies.
    pub(crate) fn leave_plan_first(&mut self, thread_id: &str) {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return };
        if self.threads[thread_index].plan_mode.take().is_some() {
            self.sync_session_access(thread_index);
            self.save();
        }
    }

    /// Wraps the message in the research prompt when plan-first is selected and no research is under way.
    pub(crate) fn plan_first_prompt(&mut self, thread_index: usize, prompt: String) -> String {
        let thread = &mut self.threads[thread_index];
        let selected = thread.current_mode.as_deref() == Some(PLAN_FIRST_MODE_ID);
        let starts_research = selected && matches!(thread.plan_phase(), PlanPhase::Off | PlanPhase::Proposed | PlanPhase::Done);
        if !starts_research {
            return prompt;
        }
        let restore_mode = thread.plan_mode.as_ref().and_then(|state| state.restore_mode.clone());
        thread.plan_mode = Some(PlanModeState::researching(restore_mode));
        self.switch_agent_mode(thread_index, true);
        prompt::research_prompt(&prompt)
    }

    /// Puts the agent into its own read-only mode (or back to the mode it had). Nothing when it offers none.
    pub(crate) fn switch_agent_mode(&mut self, thread_index: usize, read_only: bool) {
        self.sync_session_access(thread_index);
        let thread = &self.threads[thread_index];
        let is_mirai_agent = self.pool.agent(thread.agent_index).spec.provider == "mirai-agent";
        let wanted = if read_only {
            agent_read_only_mode(thread, is_mirai_agent)
        } else {
            thread.plan_mode.as_ref().and_then(|state| state.restore_mode.clone()).or_else(|| is_mirai_agent.then(|| "default".to_string()))
        };
        let (Some(mode_id), Some(session_id)) = (wanted, thread.session_id.clone()) else { return };
        let (agent_index, mode_config_id) = (thread.agent_index, thread.mode_config_id.clone());
        let pool = self.pool.clone();
        tokio::spawn(async move {
            if let Ok(connection) = pool.wake(agent_index).await {
                let _ = connection.set_mode(&session_id, &mode_id, mode_config_id.as_deref()).await;
            }
        });
    }
}
