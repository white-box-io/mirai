//! Where each roadmap step stands: sub-thread steps from their child thread, "here" steps from the agent's plan.

use super::*;

/// A child thread's state as a step status. A failed child is not done: the step goes back to pending.
fn child_status(child: &Thread) -> StepStatus {
    if child.is_busy() {
        StepStatus::Working
    } else if child.turns == 0 {
        StepStatus::Queued
    } else if child.state == ThreadState::Failed {
        StepStatus::Pending
    } else {
        StepStatus::Done
    }
}

fn status_from_plan_entry(plan_status: &str) -> StepStatus {
    match plan_status {
        "completed" => StepStatus::Done,
        "in_progress" => StepStatus::Working,
        _ => StepStatus::Pending,
    }
}

fn same_text(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

/// Updates the "here" steps from the agent's plan: by equal text, else by position when the lists are the same length.
/// A step that is done stays done.
pub(super) fn sync_here_steps(state: &mut PlanModeState, plan: &[(String, String)]) {
    let here_count = state.steps.iter().filter(|step| step.runs_in == StepRunsIn::Here).count();
    let same_length = plan.len() == here_count;
    let mut position = 0;
    for step in state.steps.iter_mut().filter(|step| step.runs_in == StepRunsIn::Here) {
        let by_text = plan.iter().find(|(text, _)| same_text(text, &step.text));
        let entry = by_text.or_else(|| plan.get(position).filter(|_| same_length));
        position += 1;
        if let Some((_, plan_status)) = entry.filter(|_| step.status != StepStatus::Done) {
            step.status = status_from_plan_entry(plan_status);
        }
    }
}

/// The agent stopped after running the roadmap: its unfinished "here" steps are finished.
pub(super) fn finish_here_steps(state: &mut PlanModeState) {
    for step in state.steps.iter_mut().filter(|step| step.runs_in == StepRunsIn::Here) {
        step.status = StepStatus::Done;
    }
}

/// Sub-thread steps from their threads, then the phase: all steps done ends the roadmap.
pub(crate) fn recompute(threads: &mut [Thread], thread_index: usize) {
    let Some(state) = threads.get(thread_index).and_then(|thread| thread.plan_mode.as_ref()).filter(|state| state.phase == PlanPhase::Running) else { return };
    let child_statuses: Vec<Option<StepStatus>> = state
        .steps
        .iter()
        .map(|step| {
            let child_id = step.sub_thread_id.as_deref()?;
            threads.iter().find(|thread| thread.id == child_id).map(child_status)
        })
        .collect();
    let Some(state) = threads[thread_index].plan_mode.as_mut() else { return };
    for (step, child_status) in state.steps.iter_mut().zip(child_statuses) {
        if let Some(status) = child_status {
            step.status = status;
        }
    }
    if state.all_steps_done() {
        state.phase = PlanPhase::Done;
    }
}

pub(crate) fn recompute_all(threads: &mut [Thread]) {
    for thread_index in 0..threads.len() {
        recompute(threads, thread_index);
    }
}

impl Hub {
    /// The agent's plan changed: update this thread's "here" steps.
    pub(crate) fn sync_plan_steps(&mut self, thread_index: usize) {
        let thread = &mut self.threads[thread_index];
        let plan = thread.plan.clone();
        if let Some(state) = thread.plan_mode.as_mut().filter(|state| state.phase == PlanPhase::Running) {
            sync_here_steps(state, &plan);
        }
        recompute(&mut self.threads, thread_index);
    }

    /// A turn ended on `thread_index`: it may have finished a research turn, a run turn, or a child's work.
    pub(crate) fn after_turn_plan_mode(&mut self, thread_index: usize, turn_ok: bool) {
        self.close_research_turn(thread_index, turn_ok);
        if let Some(state) = self.threads[thread_index].plan_mode.as_mut().filter(|state| state.phase == PlanPhase::Running && turn_ok) {
            finish_here_steps(state);
        }
        let own_id = self.threads[thread_index].id.clone();
        self.start_queued_steps(&own_id);
        recompute(&mut self.threads, thread_index);
        if let Some(parent_index) = self.threads[thread_index].parent_thread_id.clone().and_then(|parent_id| self.thread_index_of(&parent_id)) {
            let parent_id = self.threads[parent_index].id.clone();
            self.start_queued_steps(&parent_id);
            recompute(&mut self.threads, parent_index);
        }
    }
}
