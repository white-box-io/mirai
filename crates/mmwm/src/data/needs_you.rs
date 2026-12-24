//! Everything that waits on you, across all projects: questions (permission prompts), plans, reviews, and
//! turns that failed in the last day.

use agent::acp::PermissionRequest;
use agent::thread::{ChatItem, Review, Thread, ThreadState};
use hub::Hub;

use super::projects::{account_name, project_name, thread_title};
use super::{ages, thread_status};
use crate::kit::plural;

/// A failed turn older than this no longer waits on you; History still lists it.
const FAILED_SHOWN_FOR: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq)]
pub enum AnswerChoice {
    /// One of the agent's own options.
    Option { request_id: u64, option_id: String },
    /// Allows the command for the whole project from now on, for every agent.
    AlwaysAllow { rule: String },
    ApprovePlan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnswerOption {
    pub choice: AnswerChoice,
    pub label: String,
    /// What it means, in a few words; may be empty.
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NeedKind {
    /// A permission prompt: answer with one of the options (or refuse with words).
    Question { title: String, detail: String, command: Option<String>, options: Vec<AnswerOption> },
    /// Plan first: a roadmap waits for approval.
    Plan { steps: Vec<String> },
    /// Finished work with file changes, waiting for a look.
    Review { files: usize, added: usize, removed: usize, answer: String },
    Failed { error: String },
}

/// The list's sections, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NeedGroup {
    AsksYou,
    ReadyForReview,
    Failed,
}

impl NeedGroup {
    pub fn title(self) -> &'static str {
        match self {
            Self::AsksYou => "Asks you",
            Self::ReadyForReview => "Ready for review",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NeedItem {
    pub thread_id: String,
    pub title: String,
    pub folder: String,
    pub project: String,
    pub agent: String,
    pub provider: String,
    pub age: String,
    pub updated_unix: u64,
    pub kind: NeedKind,
}

impl NeedItem {
    pub fn group(&self) -> NeedGroup {
        match self.kind {
            NeedKind::Question { .. } | NeedKind::Plan { .. } => NeedGroup::AsksYou,
            NeedKind::Review { .. } => NeedGroup::ReadyForReview,
            NeedKind::Failed { .. } => NeedGroup::Failed,
        }
    }

    /// Stays the same while the item waits, so the picked one stays picked as others come and go.
    pub fn key(&self) -> String {
        format!("{}:{}", self.thread_id, self.group().title())
    }

    pub fn answers(&self) -> Vec<AnswerOption> {
        answers_of(&self.kind)
    }

    /// The row's second line.
    pub fn line(&self) -> String {
        match &self.kind {
            NeedKind::Question { title, command, .. } => command.clone().unwrap_or_else(|| title.clone()),
            NeedKind::Plan { steps } => format!("Plan with {} to approve", plural(steps.len(), "step")),
            NeedKind::Review { files, .. } => format!("{} changed", plural(*files, "file")),
            NeedKind::Failed { error } => error.lines().next().unwrap_or_default().to_string(),
        }
    }
}

fn option_label(option: &agent::acp::PermissionOption) -> String {
    option.name.clone().filter(|name| !name.trim().is_empty()).unwrap_or_else(|| option.option_id.replace(['_', '-'], " "))
}

fn is_kind(option: &agent::acp::PermissionOption, start: &str) -> bool {
    option.kind.as_deref().is_some_and(|kind| kind.starts_with(start))
}

/// The agent's options, with Mirai's own "Always allow" after "Allow once". The agent's own "always" is left out
/// for edits and commands: it would stop the agent from asking Mirai, whatever the access level says.
pub fn answer_options(request: &PermissionRequest, project: &str) -> Vec<AnswerOption> {
    let guarded = matches!(request.tool_kind.as_deref(), Some("execute" | "edit" | "delete" | "move"));
    let has_once = request.options.iter().any(|option| is_kind(option, "allow_once"));
    let mut answers = Vec::new();
    for option in &request.options {
        if guarded && has_once && is_kind(option, "allow_always") {
            continue;
        }
        let choice = AnswerChoice::Option { request_id: request.request_id, option_id: option.option_id.clone() };
        let note = match guarded {
            true if is_kind(option, "allow_once") => "Only this time",
            true if is_kind(option, "reject") => "The agent looks for another way",
            _ => "",
        };
        answers.push(AnswerOption { choice, label: option_label(option), note: note.into() });
        if let Some(rule) = request.always_rule.as_ref().filter(|_| is_kind(option, "allow_once")) {
            answers.push(AnswerOption { choice: AnswerChoice::AlwaysAllow { rule: rule.clone() }, label: format!("Always allow {rule}"), note: format!("No agent asks for it again in {project}") });
        }
    }
    answers
}

pub fn answers_of(kind: &NeedKind) -> Vec<AnswerOption> {
    match kind {
        NeedKind::Question { options, .. } => options.clone(),
        NeedKind::Plan { .. } => vec![AnswerOption { choice: AnswerChoice::ApprovePlan, label: "Approve the plan".into(), note: "The agent starts on it".into() }],
        NeedKind::Review { .. } | NeedKind::Failed { .. } => Vec::new(),
    }
}

/// The open question of a thread, when it has one.
pub fn question_of(thread: &Thread, project: &str) -> Option<NeedKind> {
    let request = thread.pending_permission.as_ref()?;
    let detail = request.description.clone().filter(|text| text.trim() != request.title.trim()).unwrap_or_default();
    let title = match &request.command {
        Some(_) => "May I run this command?".to_string(),
        None => request.title.clone(),
    };
    Some(NeedKind::Question { title, detail, command: request.command.clone(), options: answer_options(request, project) })
}

/// What the thread asks right now: a permission prompt, else a plan to approve.
pub fn asks_now(thread: &Thread, project: &str) -> Option<NeedKind> {
    question_of(thread, project).or_else(|| waiting_plan(thread))
}

fn waiting_plan(thread: &Thread) -> Option<NeedKind> {
    let plan = thread.plan_mode.as_ref().filter(|_| thread_status::plan_waits(thread))?;
    Some(NeedKind::Plan { steps: plan.steps.iter().map(|step| step.text.clone()).collect() })
}

fn last_answer(thread: &Thread) -> String {
    let answer = thread.items.iter().rev().find_map(|item| match item {
        ChatItem::Agent(text) => Some(text.clone()),
        _ => None,
    });
    answer.unwrap_or_default()
}

fn kinds_of(thread: &Thread, project: &str, updated_unix: u64) -> Vec<NeedKind> {
    let mut kinds: Vec<NeedKind> = question_of(thread, project).into_iter().chain(waiting_plan(thread)).collect();
    if thread.review == Review::Waiting && !thread.is_busy() {
        let added = thread.changes.iter().map(|change| change.added).sum();
        let removed = thread.changes.iter().map(|change| change.removed).sum();
        kinds.push(NeedKind::Review { files: thread.changes.len(), added, removed, answer: last_answer(thread) });
    }
    let failed_lately = agent::quota::now_seconds().saturating_sub(updated_unix) < FAILED_SHOWN_FOR;
    if thread.state == ThreadState::Failed && failed_lately {
        kinds.push(NeedKind::Failed { error: thread.last_error().unwrap_or_else(|| "The turn stopped with an error.".into()) });
    }
    kinds
}

/// Questions first, then reviews, then failures; newest first within each.
pub fn needs_you_items(hub: &Hub) -> Vec<NeedItem> {
    let mut items: Vec<NeedItem> = Vec::new();
    for thread in hub.threads.iter().filter(|thread| !thread.archived) {
        let updated_unix = thread_status::last_active_unix(thread);
        let project = project_name(hub, &thread.cwd);
        for kind in kinds_of(thread, &project, updated_unix) {
            items.push(NeedItem {
                thread_id: thread.id.clone(),
                title: thread_title(thread),
                folder: thread.cwd.clone(),
                project: project.clone(),
                agent: account_name(hub, thread),
                provider: hub.pool.agent(thread.agent_index).spec.provider.clone(),
                age: ages::age_of(updated_unix),
                updated_unix,
                kind,
            });
        }
    }
    items.sort_by(|left, right| left.group().cmp(&right.group()).then(right.updated_unix.cmp(&left.updated_unix)));
    items
}

/// "2 questions, 1 review across 3 projects"
pub fn summary_line(items: &[NeedItem]) -> String {
    let count = |group: NeedGroup| items.iter().filter(|item| item.group() == group).count();
    let mut projects: Vec<&str> = items.iter().map(|item| item.folder.as_str()).collect();
    projects.sort_unstable();
    projects.dedup();
    let parts: Vec<String> = [(count(NeedGroup::AsksYou), "question"), (count(NeedGroup::ReadyForReview), "review"), (count(NeedGroup::Failed), "failure")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, word)| plural(count, word))
        .collect();
    if parts.is_empty() {
        return "Nothing waits".into();
    }
    format!("{} across {}", parts.join(", "), plural(projects.len(), "project"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(folder: &str, kind: NeedKind) -> NeedItem {
        NeedItem {
            thread_id: folder.into(),
            title: String::new(),
            folder: folder.into(),
            project: String::new(),
            agent: String::new(),
            provider: String::new(),
            age: String::new(),
            updated_unix: 0,
            kind,
        }
    }

    #[::core::prelude::v1::test]
    fn summary_counts_each_kind_and_the_projects() {
        let question = || NeedKind::Question { title: String::new(), detail: String::new(), command: None, options: Vec::new() };
        let review = NeedKind::Review { files: 3, added: 42, removed: 8, answer: String::new() };
        let items = vec![item("a", question()), item("b", question()), item("a", review)];
        assert_eq!(summary_line(&items), "2 questions, 1 review across 2 projects");
        assert_eq!(summary_line(&[]), "Nothing waits");
    }

    #[::core::prelude::v1::test]
    fn always_allow_is_mirais_own() {
        let option = |kind: &str| agent::acp::PermissionOption { option_id: kind.into(), kind: Some(kind.into()), name: None };
        let request = PermissionRequest {
            request_id: 7,
            tool_call_id: None,
            tool_kind: Some("execute".into()),
            title: "Run".into(),
            description: None,
            options: vec![option("allow_always"), option("allow_once"), option("reject_once")],
            command: Some("cargo add serde".into()),
            always_rule: Some("cargo add".into()),
            paths: Vec::new(),
        };
        let labels: Vec<String> = answer_options(&request, "koe").into_iter().map(|answer| answer.label).collect();
        assert_eq!(labels, ["allow once", "Always allow cargo add", "reject once"]);
    }

    #[::core::prelude::v1::test]
    fn keys_tell_a_threads_question_from_its_review() {
        let question = item("a", NeedKind::Plan { steps: Vec::new() });
        let failed = item("a", NeedKind::Failed { error: "limit\nmore".into() });
        assert_ne!(question.key(), failed.key());
        assert_eq!(failed.line(), "limit");
    }
}
