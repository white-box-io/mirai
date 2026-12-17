//! The words sent to the agent: the research prefix, the run message and the sub-thread task.

use super::*;

pub(super) fn research_prompt(request: &str) -> String {
    format!(
        "PLAN FIRST. Do not change anything yet.\n\
         1. Research read-only: read and search files, nothing else. Edits, writes, deletes, moves and shell commands are refused until the user approves.\n\
         2. Say in a few short lines what you read.\n\
         3. Call the mirai tool roadmap_propose with the steps, in order. Each step has text and runs_in: \"here\" for small steps you do yourself, \
         \"sub-thread\" for big or parallel steps another worker can do alone. Give a sub-thread step all the context it needs.\n\
         4. After roadmap_propose, end your turn at once. The user approves, edits or rejects the roadmap.\n\n\
         The request:\n{request}"
    )
}

fn numbered(steps: &[&RoadmapStep]) -> String {
    steps.iter().enumerate().map(|(position, step)| format!("{}. {}", position + 1, step.text)).collect::<Vec<_>>().join("\n")
}

/// Sent to the thread itself after approval.
pub(super) fn run_prompt(steps: &[RoadmapStep]) -> String {
    let here: Vec<&RoadmapStep> = steps.iter().filter(|step| step.runs_in == StepRunsIn::Here).collect();
    let elsewhere: Vec<&RoadmapStep> = steps.iter().filter(|step| step.runs_in == StepRunsIn::SubThread).collect();
    let mut prompt = String::from("The user approved the roadmap. You may change files now.\n");
    if here.is_empty() {
        prompt.push_str("Every step runs in a sub-thread; do none of them yourself. Wait for the workers' reports, review them, and send fixes with review_fix.\n");
    } else {
        prompt.push_str(&format!("Do these steps yourself, in order:\n{}\n", numbered(&here)));
        prompt.push_str("Keep your plan or todo list up to date: use exactly these step texts and mark each one in progress, then completed.\n");
    }
    if !elsewhere.is_empty() {
        prompt.push_str(&format!("These steps already run in sub-threads. Do not do them yourself; review their reports when they arrive:\n{}\n", numbered(&elsewhere)));
    }
    prompt
}

/// The task text a sub-thread worker gets for one step.
pub(super) fn sub_thread_prompt(step: &RoadmapStep, steps: &[RoadmapStep]) -> String {
    let overview: Vec<String> = steps.iter().enumerate().map(|(position, other)| format!("{}. {}", position + 1, other.text)).collect();
    format!(
        "You do one step of a larger roadmap. Do only this step, then stop and report what you changed.\n\nYour step:\n{}\n\nThe whole roadmap, for context:\n{}",
        step.text,
        overview.join("\n")
    )
}

/// The roadmap as text for the composer, to edit and send back.
pub(super) fn roadmap_as_text(steps: &[RoadmapStep]) -> String {
    let lines: Vec<String> = steps
        .iter()
        .enumerate()
        .map(|(position, step)| match step.runs_in {
            StepRunsIn::Here => format!("{}. {}", position + 1, step.text),
            StepRunsIn::SubThread => format!("{}. {} [sub-thread]", position + 1, step.text),
        })
        .collect();
    format!("Change the roadmap like this, then propose it again with roadmap_propose:\n{}", lines.join("\n"))
}
