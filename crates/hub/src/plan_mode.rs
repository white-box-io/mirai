//! Plan-first mode: the agent researches read-only, proposes a roadmap, and runs it after you approve.

use agent::thread::{ChatItem, PLAN_FIRST_MODE_ID, PlanModeState, PlanPhase, RoadmapStep, StepRunsIn, StepStatus, Thread, ThreadState};
use serde_json::{Value, json};

use crate::Hub;

mod approve;
mod entry;
mod phase_gate;
mod prompt;
mod propose;
mod step_status;

pub use phase_gate::may_run_tool;
pub(crate) use entry::{prepare_loaded_threads, with_plan_first_mode};
pub(crate) use step_status::recompute_all;

fn error(message: impl Into<String>) -> Value {
    json!({ "error": message.into() })
}

/// The roadmap as JSON for replies and thread summaries.
pub fn steps_json(steps: &[RoadmapStep]) -> Vec<Value> {
    steps
        .iter()
        .map(|step| json!({ "text": step.text, "runsIn": step.runs_in.label(), "status": step.status.label(), "subThreadId": step.sub_thread_id }))
        .collect()
}

/// `planMode` for a thread summary: phase, steps and what research read. None outside plan-first mode.
pub fn plan_mode_json(thread: &Thread) -> Option<Value> {
    let state = thread.plan_mode.as_ref()?;
    Some(json!({ "phase": state.phase.label(), "steps": steps_json(&state.steps), "researchLines": state.research_lines }))
}

#[cfg(test)]
mod tests;
