//! The agent's roadmap arrives (roadmap_propose), or is taken from its last plan when it never calls the tool.

use super::*;

const MAX_STEPS: usize = 30;

fn usable_steps(steps: Vec<RoadmapStep>) -> Vec<RoadmapStep> {
    steps
        .into_iter()
        .map(|step| RoadmapStep::new(step.text.trim(), step.runs_in))
        .filter(|step| !step.text.is_empty())
        .take(MAX_STEPS)
        .collect()
}

/// The agent's last plan as steps that all run here.
pub(super) fn steps_from_agent_plan(plan: &[(String, String)]) -> Vec<RoadmapStep> {
    usable_steps(plan.iter().map(|(text, _)| RoadmapStep::new(text.as_str(), StepRunsIn::Here)).collect())
}

impl Hub {
    pub(crate) fn propose_roadmap(&mut self, thread_id: &str, steps: Vec<RoadmapStep>) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return error("no such thread") };
        let thread = &mut self.threads[thread_index];
        if thread.plan_phase() != PlanPhase::Researching {
            return error("this thread is not researching a roadmap; plan first has to be selected and a message sent");
        }
        let steps = usable_steps(steps);
        if steps.is_empty() {
            return error("roadmap_propose needs at least one step with text");
        }
        let count = steps.len();
        if let Some(state) = thread.plan_mode.as_mut() {
            state.propose(steps);
        }
        self.save();
        json!({ "threadId": thread_id, "phase": "proposed", "steps": count, "note": "Roadmap saved. End your turn now and wait for the user to approve it." })
    }

    /// A research turn ended without roadmap_propose: the agent's last plan becomes the roadmap (all steps here).
    pub(crate) fn close_research_turn(&mut self, thread_index: usize, turn_ok: bool) {
        let thread = &mut self.threads[thread_index];
        if thread.plan_phase() != PlanPhase::Researching || !turn_ok {
            return;
        }
        let steps = steps_from_agent_plan(&thread.plan);
        if steps.is_empty() {
            thread.items.push(ChatItem::Note("plan first: the agent ended without a roadmap. Ask it to call roadmap_propose.".into()));
            return;
        }
        if let Some(state) = thread.plan_mode.as_mut() {
            state.propose(steps);
        }
        thread.items.push(ChatItem::Note("plan first: no roadmap_propose call, so the agent's last plan is the roadmap".into()));
    }
}
