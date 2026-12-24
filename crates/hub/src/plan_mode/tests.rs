use super::entry::agent_read_only_mode;
use super::phase_gate::{reject_option_id, tool_kind_of_request};
use super::propose::steps_from_agent_plan;
use super::step_status::{recompute, sync_here_steps};
use super::*;
use agent::acp::{PermissionOption, PermissionRequest, SessionMode};

fn step(text: &str, runs_in: StepRunsIn) -> RoadmapStep {
    RoadmapStep::new(text, runs_in)
}

fn running_thread(steps: Vec<RoadmapStep>) -> Thread {
    let mut thread = Thread::new(0, "F:\\app".into());
    let mut state = PlanModeState::researching(None);
    state.propose(steps);
    state.phase = PlanPhase::Running;
    thread.plan_mode = Some(state);
    thread
}

fn request(kind: Option<&str>, tool_call_id: Option<&str>) -> PermissionRequest {
    PermissionRequest { request_id: 1, tool_call_id: tool_call_id.map(String::from), tool_kind: kind.map(String::from), title: "t".into(), description: None, options: Vec::new(), command: None, always_rule: None, paths: Vec::new() }
}

fn option(option_id: &str, kind: &str) -> PermissionOption {
    PermissionOption { option_id: option_id.into(), kind: Some(kind.into()), name: None }
}

#[test]
fn changing_tools_are_refused_while_researching_and_proposed() {
    for phase in [PlanPhase::Researching, PlanPhase::Proposed] {
        for kind in ["edit", "write", "delete", "move", "execute", "Execute"] {
            assert!(!may_run_tool(phase, kind), "{phase:?} {kind}");
        }
        for kind in ["read", "search", "fetch", "think", "other", "switch_mode", ""] {
            assert!(may_run_tool(phase, kind), "{phase:?} {kind}");
        }
    }
}

#[test]
fn every_tool_runs_outside_the_read_only_phases() {
    for phase in [PlanPhase::Off, PlanPhase::Running, PlanPhase::Done] {
        assert!(may_run_tool(phase, "edit") && may_run_tool(phase, "execute"));
    }
}

#[test]
fn the_tool_kind_comes_from_the_request_or_the_earlier_tool_call() {
    let mut thread = Thread::new(0, "F:\\app".into());
    thread.items.push(ChatItem::Tool { id: "call-1".into(), title: "Edit a.rs".into(), kind: "edit".into(), status: "pending".into(), details: Default::default() });
    assert_eq!(tool_kind_of_request(&thread, &request(Some("execute"), None)).as_deref(), Some("execute"));
    assert_eq!(tool_kind_of_request(&thread, &request(None, Some("call-1"))).as_deref(), Some("edit"));
    assert_eq!(tool_kind_of_request(&thread, &request(None, Some("other"))), None);
}

#[test]
fn rejection_prefers_reject_once_then_always_then_none() {
    let both = [option("a", "allow_once"), option("ra", "reject_always"), option("ro", "reject_once")];
    assert_eq!(reject_option_id(&both).as_deref(), Some("ro"));
    assert_eq!(reject_option_id(&both[..2]).as_deref(), Some("ra"));
    assert_eq!(reject_option_id(&both[..1]), None);
}

#[test]
fn here_steps_follow_the_agent_plan_by_text() {
    let mut state = PlanModeState::researching(None);
    state.propose(vec![step("Add table", StepRunsIn::Here), step("Write tests", StepRunsIn::SubThread), step("Wire UI", StepRunsIn::Here)]);
    let plan = vec![("wire ui".to_string(), "in_progress".to_string()), ("Add table".to_string(), "completed".to_string())];
    sync_here_steps(&mut state, &plan);
    assert_eq!(state.steps[0].status, StepStatus::Done);
    assert_eq!(state.steps[1].status, StepStatus::Pending);
    assert_eq!(state.steps[2].status, StepStatus::Working);
}

#[test]
fn here_steps_fall_back_to_position_and_done_stays_done() {
    let mut state = PlanModeState::researching(None);
    state.propose(vec![step("One", StepRunsIn::Here), step("Two", StepRunsIn::Here)]);
    state.steps[0].status = StepStatus::Done;
    let plan = vec![("first thing".to_string(), "pending".to_string()), ("second thing".to_string(), "completed".to_string())];
    sync_here_steps(&mut state, &plan);
    assert_eq!(state.steps[0].status, StepStatus::Done);
    assert_eq!(state.steps[1].status, StepStatus::Done);
}

#[test]
fn sub_thread_steps_follow_their_child_thread() {
    let mut busy = Thread::new(0, "F:\\app".into());
    busy.state = ThreadState::Running;
    busy.turns = 1;
    let mut finished = Thread::new(0, "F:\\app".into());
    finished.turns = 1;
    let not_started = Thread::new(0, "F:\\app".into());
    let mut failed = Thread::new(0, "F:\\app".into());
    failed.turns = 1;
    failed.state = ThreadState::Failed;
    let mut steps = vec![step("a", StepRunsIn::SubThread), step("b", StepRunsIn::SubThread), step("c", StepRunsIn::SubThread), step("d", StepRunsIn::SubThread)];
    for (step, child) in steps.iter_mut().zip([&busy, &finished, &not_started, &failed]) {
        step.sub_thread_id = Some(child.id.clone());
    }
    let mut threads = vec![running_thread(steps), busy, finished, not_started, failed];
    recompute(&mut threads, 0);
    let statuses: Vec<StepStatus> = threads[0].plan_mode.as_ref().unwrap().steps.iter().map(|step| step.status).collect();
    assert_eq!(statuses, [StepStatus::Working, StepStatus::Done, StepStatus::Queued, StepStatus::Pending]);
    assert_eq!(threads[0].plan_phase(), PlanPhase::Running);
}

#[test]
fn all_steps_done_ends_the_roadmap() {
    let mut finished = Thread::new(0, "F:\\app".into());
    finished.turns = 1;
    let mut here = step("here", StepRunsIn::Here);
    here.status = StepStatus::Done;
    let mut sub = step("sub", StepRunsIn::SubThread);
    sub.sub_thread_id = Some(finished.id.clone());
    let mut threads = vec![running_thread(vec![here, sub]), finished];
    recompute(&mut threads, 0);
    assert_eq!(threads[0].plan_phase(), PlanPhase::Done);
}

#[test]
fn recompute_leaves_a_roadmap_that_is_not_running_alone() {
    let mut thread = running_thread(vec![step("a", StepRunsIn::Here)]);
    thread.plan_mode.as_mut().unwrap().phase = PlanPhase::Proposed;
    let mut threads = vec![thread];
    recompute(&mut threads, 0);
    assert_eq!(threads[0].plan_phase(), PlanPhase::Proposed);
}

#[test]
fn the_agent_plan_becomes_here_steps_and_blank_lines_drop_out() {
    let plan = vec![("Read the code".to_string(), "completed".to_string()), ("  ".to_string(), "pending".to_string()), (" Fix it ".to_string(), "pending".to_string())];
    let steps = steps_from_agent_plan(&plan);
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[1].text, "Fix it");
    assert!(steps.iter().all(|step| step.runs_in == StepRunsIn::Here && step.status == StepStatus::Pending));
}

#[test]
fn plan_first_joins_the_mode_list_once_and_stays_picked() {
    let mut thread = Thread::new(0, "F:\\app".into());
    thread.modes.push(SessionMode { id: "default".into(), name: "Default".into(), description: String::new() });
    with_plan_first_mode(&mut thread);
    with_plan_first_mode(&mut thread);
    assert_eq!(thread.modes.iter().filter(|mode| mode.id == PLAN_FIRST_MODE_ID).count(), 1);
    assert_eq!(thread.current_mode, None);
    thread.plan_mode = Some(PlanModeState::default());
    with_plan_first_mode(&mut thread);
    assert_eq!(thread.current_mode.as_deref(), Some(PLAN_FIRST_MODE_ID));
}

#[test]
fn the_agents_own_read_only_mode_is_found() {
    let mut thread = Thread::new(0, "F:\\app".into());
    assert_eq!(agent_read_only_mode(&thread, false), None);
    assert_eq!(agent_read_only_mode(&thread, true).as_deref(), Some("read-only"));
    thread.modes.push(SessionMode { id: "plan".into(), name: "Plan".into(), description: String::new() });
    assert_eq!(agent_read_only_mode(&thread, false).as_deref(), Some("plan"));
}

#[test]
fn prompts_carry_the_request_and_the_steps() {
    let research = super::prompt::research_prompt("add a login page");
    assert!(research.contains("add a login page") && research.contains("roadmap_propose") && research.contains("sub-thread"));
    let steps = vec![step("Add table", StepRunsIn::Here), step("Write tests", StepRunsIn::SubThread)];
    let run = super::prompt::run_prompt(&steps);
    assert!(run.contains("1. Add table") && run.contains("1. Write tests") && run.contains("Do not do them yourself"));
    let only_sub = super::prompt::run_prompt(&steps[1..]);
    assert!(only_sub.contains("Every step runs in a sub-thread"));
    let text = super::prompt::roadmap_as_text(&steps);
    assert!(text.contains("2. Write tests [sub-thread]"));
    assert!(super::prompt::sub_thread_prompt(&steps[1], &steps).contains("Your step:\nWrite tests"));
}

#[test]
fn thread_json_shows_phase_steps_and_research() {
    let mut thread = running_thread(vec![step("a", StepRunsIn::SubThread)]);
    thread.plan_mode.as_mut().unwrap().research_lines.push("Read x".into());
    let shown = plan_mode_json(&thread).unwrap();
    assert_eq!(shown["phase"], "running");
    assert_eq!(shown["steps"][0]["runsIn"], "sub-thread");
    assert_eq!(shown["researchLines"][0], "Read x");
    assert!(plan_mode_json(&Thread::new(0, "F:\\app".into())).is_none());
}
