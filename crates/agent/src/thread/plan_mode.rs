//! Plan-first mode: the agent researches read-only, proposes a roadmap, then runs it after you approve.

use super::*;

/// Mirai-side mode id; the agent never sees it.
pub const PLAN_FIRST_MODE_ID: &str = "mirai:plan-first";

const MAX_RESEARCH_LINES: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanPhase {
    #[default]
    Off,
    Researching,
    Proposed,
    Running,
    Done,
}

impl PlanPhase {
    /// Researching and waiting for approval: no tool may change anything.
    pub fn is_read_only(self) -> bool {
        matches!(self, Self::Researching | Self::Proposed)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Researching => "researching",
            Self::Proposed => "proposed",
            Self::Running => "running",
            Self::Done => "done",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRunsIn {
    #[default]
    Here,
    SubThread,
}

impl StepRunsIn {
    /// "here", "sub-thread", "sub_thread" or "subthread"; anything else runs here.
    pub fn from_label(label: &str) -> Self {
        match label.trim().to_lowercase().replace(['-', '_', ' '], "").as_str() {
            "subthread" => Self::SubThread,
            _ => Self::Here,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Here => "here",
            Self::SubThread => "sub-thread",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    #[default]
    Pending,
    Working,
    Done,
    Queued,
}

impl StepStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Working => "working",
            Self::Done => "done",
            Self::Queued => "queued",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoadmapStep {
    pub text: String,
    #[serde(default)]
    pub runs_in: StepRunsIn,
    #[serde(default)]
    pub status: StepStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_thread_id: Option<String>,
}

impl RoadmapStep {
    pub fn new(text: impl Into<String>, runs_in: StepRunsIn) -> Self {
        Self { text: text.into(), runs_in, status: StepStatus::Pending, sub_thread_id: None }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanModeState {
    #[serde(default)]
    pub phase: PlanPhase,
    #[serde(default)]
    pub steps: Vec<RoadmapStep>,
    /// What the agent read while researching (tool titles), for the research card.
    #[serde(default)]
    pub research_lines: Vec<String>,
    /// The agent's own mode before research began, put back when you approve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore_mode: Option<String>,
}

impl PlanModeState {
    pub fn researching(restore_mode: Option<String>) -> Self {
        Self { phase: PlanPhase::Researching, steps: Vec::new(), research_lines: Vec::new(), restore_mode }
    }

    pub fn propose(&mut self, steps: Vec<RoadmapStep>) {
        self.steps = steps;
        self.phase = PlanPhase::Proposed;
    }

    pub fn all_steps_done(&self) -> bool {
        !self.steps.is_empty() && self.steps.iter().all(|step| step.status == StepStatus::Done)
    }
}

impl Thread {
    pub fn plan_phase(&self) -> PlanPhase {
        self.plan_mode.as_ref().map(|state| state.phase).unwrap_or_default()
    }

    /// Remembers what a read-only tool looked at while the agent researches.
    pub(super) fn note_research_line(&mut self, kind: &str, title: &str) {
        let Some(state) = self.plan_mode.as_mut().filter(|state| state.phase == PlanPhase::Researching) else { return };
        let is_reading = matches!(kind, "read" | "search" | "fetch");
        let is_new = state.research_lines.last().map(String::as_str) != Some(title);
        if is_reading && !title.is_empty() && is_new && state.research_lines.len() < MAX_RESEARCH_LINES {
            state.research_lines.push(title.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_steps() -> Vec<RoadmapStep> {
        vec![RoadmapStep::new("add the table", StepRunsIn::Here), RoadmapStep::new("write the tests", StepRunsIn::SubThread)]
    }

    #[test]
    fn runs_in_labels_are_forgiving() {
        assert_eq!(StepRunsIn::from_label("sub-thread"), StepRunsIn::SubThread);
        assert_eq!(StepRunsIn::from_label("Sub_Thread"), StepRunsIn::SubThread);
        assert_eq!(StepRunsIn::from_label("here"), StepRunsIn::Here);
        assert_eq!(StepRunsIn::from_label("nonsense"), StepRunsIn::Here);
    }

    #[test]
    fn only_research_and_proposed_are_read_only() {
        assert!(PlanPhase::Researching.is_read_only() && PlanPhase::Proposed.is_read_only());
        assert!(!PlanPhase::Off.is_read_only() && !PlanPhase::Running.is_read_only() && !PlanPhase::Done.is_read_only());
    }

    #[test]
    fn propose_stores_steps_and_moves_the_phase() {
        let mut state = PlanModeState::researching(Some("default".into()));
        state.propose(two_steps());
        assert_eq!(state.phase, PlanPhase::Proposed);
        assert_eq!(state.steps.len(), 2);
        assert!(!state.all_steps_done());
        state.steps.iter_mut().for_each(|step| step.status = StepStatus::Done);
        assert!(state.all_steps_done());
    }

    #[test]
    fn plan_mode_is_saved_and_old_files_load_without_it() {
        let mut thread = Thread::new(0, "C:\\work".into());
        let mut state = PlanModeState::researching(None);
        state.propose(two_steps());
        state.steps[1].sub_thread_id = Some("t1".into());
        thread.plan_mode = Some(state.clone());
        let mut saved_json = serde_json::to_value(thread.to_saved("codex")).unwrap();
        let restored = Thread::from_saved(serde_json::from_value(saved_json.clone()).unwrap(), 0);
        assert_eq!(restored.plan_mode, Some(state));
        saved_json.as_object_mut().unwrap().remove("plan_mode");
        assert_eq!(Thread::from_saved(serde_json::from_value(saved_json).unwrap(), 0).plan_mode, None);
    }

    #[test]
    fn a_thread_without_plan_mode_stays_out_of_the_saved_file() {
        let thread = Thread::new(0, "C:\\work".into());
        let saved_json = serde_json::to_value(thread.to_saved("codex")).unwrap();
        assert!(saved_json.get("plan_mode").is_none());
        assert_eq!(thread.plan_phase(), PlanPhase::Off);
    }

    #[test]
    fn research_lines_keep_only_reads_while_researching() {
        let mut thread = Thread::new(0, "C:\\work".into());
        thread.note_research_line("read", "Read a.rs");
        assert!(thread.plan_mode.is_none());
        thread.plan_mode = Some(PlanModeState::researching(None));
        thread.note_research_line("read", "Read a.rs");
        thread.note_research_line("read", "Read a.rs");
        thread.note_research_line("edit", "Edit b.rs");
        thread.note_research_line("search", "Grep foo");
        assert_eq!(thread.plan_mode.as_ref().unwrap().research_lines, ["Read a.rs", "Grep foo"]);
    }
}
