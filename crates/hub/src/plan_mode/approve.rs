//! Approving the roadmap starts its sub-thread steps and tells the thread to run the rest; editing hands the steps back as text.

use super::*;
use crate::family;

impl Hub {
    pub(crate) fn roadmap_approve(&mut self, thread_id: String) -> Value {
        let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
        let thread = &self.threads[thread_index];
        if thread.plan_phase() != PlanPhase::Proposed {
            return error("no roadmap is waiting for approval on this thread");
        }
        if thread.is_busy() {
            return error("the thread is still running; approve when its turn ends");
        }
        let cannot_start_workers = family::depth_of(&self.threads, &thread_id) >= family::MAX_DEPTH;
        let Some(state) = self.threads[thread_index].plan_mode.as_mut() else { return error("no roadmap") };
        state.phase = PlanPhase::Running;
        if cannot_start_workers {
            state.steps.iter_mut().for_each(|step| step.runs_in = StepRunsIn::Here);
        }
        self.switch_agent_mode(thread_index, false);
        for step_index in self.sub_thread_step_indexes(thread_index) {
            self.start_sub_thread_step(thread_index, step_index);
        }
        let steps = self.threads[thread_index].plan_mode.as_ref().map(|state| state.steps.clone()).unwrap_or_default();
        self.send_internal_message(thread_id.clone(), prompt::run_prompt(&steps));
        self.save();
        json!({ "threadId": thread_id, "phase": "running", "steps": steps_json(&steps) })
    }

    /// The steps as text for the composer; the thread stays as it is until you send it.
    pub(crate) fn roadmap_edit(&mut self, thread_id: &str) -> Value {
        let Some(thread) = self.thread(thread_id) else { return error("no such thread") };
        let steps = thread.plan_mode.as_ref().map(|state| state.steps.as_slice()).unwrap_or_default();
        if steps.is_empty() {
            return error("there is no roadmap to edit");
        }
        json!({ "threadId": thread_id, "text": prompt::roadmap_as_text(steps) })
    }

    fn sub_thread_step_indexes(&self, thread_index: usize) -> Vec<usize> {
        let steps = self.threads[thread_index].plan_mode.as_ref().map(|state| state.steps.as_slice()).unwrap_or_default();
        steps.iter().enumerate().filter(|(_, step)| step.runs_in == StepRunsIn::SubThread && step.sub_thread_id.is_none()).map(|(index, _)| index).collect()
    }

    fn set_step_status(&mut self, thread_index: usize, step_index: usize, status: StepStatus, sub_thread_id: Option<String>) {
        let step = self.threads[thread_index].plan_mode.as_mut().and_then(|state| state.steps.get_mut(step_index));
        if let Some(step) = step {
            step.status = status;
            step.sub_thread_id = sub_thread_id.or(step.sub_thread_id.take());
        }
    }

    /// Starts one sub-thread step as a worker of this thread; over the worker limit it waits as queued.
    pub(crate) fn start_sub_thread_step(&mut self, thread_index: usize, step_index: usize) {
        let parent_id = self.threads[thread_index].id.clone();
        if family::refusal_to_start(&self.threads, &parent_id).is_some() {
            self.set_step_status(thread_index, step_index, StepStatus::Queued, None);
            return;
        }
        let cwd = self.threads[thread_index].cwd.clone();
        let steps = self.threads[thread_index].plan_mode.as_ref().map(|state| state.steps.clone()).unwrap_or_default();
        let Some(step) = steps.get(step_index) else { return };
        let task = prompt::sub_thread_prompt(step, &steps);
        let started = self.start_task("auto".into(), task, Some(cwd), None, Vec::new(), None, Some(parent_id));
        match started.get("threadId").and_then(Value::as_str) {
            Some(sub_thread_id) => self.set_step_status(thread_index, step_index, StepStatus::Working, Some(sub_thread_id.to_string())),
            None => {
                let reason = started.get("error").and_then(Value::as_str).unwrap_or("could not start").to_string();
                self.threads[thread_index].items.push(ChatItem::Note(format!("plan first: step {} waits ({reason})", step_index + 1)));
                self.set_step_status(thread_index, step_index, StepStatus::Queued, None);
            }
        }
    }

    /// A worker finished: queued steps of a running roadmap start while there is room.
    pub(crate) fn start_queued_steps(&mut self, thread_id: &str) {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return };
        let Some(state) = self.threads[thread_index].plan_mode.as_ref().filter(|state| state.phase == PlanPhase::Running) else { return };
        let queued: Vec<usize> = state.steps.iter().enumerate().filter(|(_, step)| step.status == StepStatus::Queued && step.sub_thread_id.is_none()).map(|(index, _)| index).collect();
        for step_index in queued {
            if family::refusal_to_start(&self.threads, thread_id).is_some() {
                break;
            }
            self.start_sub_thread_step(thread_index, step_index);
            if self.step_is_queued(thread_index, step_index) {
                break;
            }
        }
    }

    fn step_is_queued(&self, thread_index: usize, step_index: usize) -> bool {
        let steps = self.threads[thread_index].plan_mode.as_ref().map(|state| state.steps.as_slice()).unwrap_or_default();
        steps.get(step_index).is_some_and(|step| step.status == StepStatus::Queued)
    }
}
