//! Everything that waits on you, across all projects: questions (permission prompts), reviews and plans.

use agent::thread::{Review, Thread};
use hub::Hub;

use super::projects::{agent_label, project_name, thread_title};
use super::{ages, thread_status};

#[derive(Clone, Debug)]
pub struct AnswerOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub enum NeedKind {
    /// A permission prompt: answer with one of the options (or cancel).
    Question { request_id: u64, text: String, options: Vec<AnswerOption> },
    /// Finished work with file changes, waiting for a look.
    Review { files: usize, added: usize, removed: usize },
    /// Plan first: a roadmap waits for approval.
    Plan { steps: usize },
}

#[derive(Clone, Debug)]
pub struct NeedItem {
    pub thread_id: String,
    pub title: String,
    pub folder: String,
    pub project: String,
    pub agent: String,
    pub age: String,
    pub kind: NeedKind,
}

impl NeedItem {
    pub fn is_question(&self) -> bool {
        !matches!(self.kind, NeedKind::Review { .. })
    }
}

/// "Allow once" from an option, else its id.
fn option_label(option: &agent::acp::PermissionOption) -> String {
    option.name.clone().filter(|name| !name.trim().is_empty()).unwrap_or_else(|| option.option_id.replace(['_', '-'], " "))
}

fn kinds_of(thread: &Thread) -> Vec<NeedKind> {
    let mut kinds = Vec::new();
    if let Some(request) = &thread.pending_permission {
        let text = request.description.clone().filter(|text| !text.trim().is_empty()).unwrap_or_else(|| request.title.clone());
        let options = request.options.iter().map(|option| AnswerOption { id: option.option_id.clone(), label: option_label(option) }).collect();
        kinds.push(NeedKind::Question { request_id: request.request_id, text, options });
    }
    if thread_status::plan_waits(thread) {
        let steps = thread.plan_mode.as_ref().map(|plan| plan.steps.len()).unwrap_or(0);
        kinds.push(NeedKind::Plan { steps });
    }
    if thread.review == Review::Waiting {
        let added = thread.changes.iter().map(|change| change.added).sum();
        let removed = thread.changes.iter().map(|change| change.removed).sum();
        kinds.push(NeedKind::Review { files: thread.changes.len(), added, removed });
    }
    kinds
}

/// Questions first, then reviews; newest first within each.
pub fn needs_you_items(hub: &Hub) -> Vec<NeedItem> {
    let mut items: Vec<(u64, NeedItem)> = Vec::new();
    for thread in hub.threads.iter().filter(|thread| !thread.archived) {
        let updated = thread_status::last_active_unix(thread);
        for kind in kinds_of(thread) {
            items.push((
                updated,
                NeedItem {
                    thread_id: thread.id.clone(),
                    title: thread_title(thread),
                    folder: thread.cwd.clone(),
                    project: project_name(hub, &thread.cwd),
                    agent: agent_label(hub, thread),
                    age: ages::age_of(updated),
                    kind,
                },
            ));
        }
    }
    items.sort_by(|(left_time, left), (right_time, right)| right.is_question().cmp(&left.is_question()).then(right_time.cmp(left_time)));
    items.into_iter().map(|(_, item)| item).collect()
}

/// "2 questions, 1 review across 3 projects."
pub fn summary_line(items: &[NeedItem]) -> String {
    let questions = items.iter().filter(|item| item.is_question()).count();
    let reviews = items.len() - questions;
    let mut projects: Vec<&str> = items.iter().map(|item| item.folder.as_str()).collect();
    projects.sort_unstable();
    projects.dedup();
    let mut parts = Vec::new();
    if questions > 0 {
        parts.push(plural(questions, "question"));
    }
    if reviews > 0 {
        parts.push(plural(reviews, "review"));
    }
    if parts.is_empty() {
        return "Nothing waits on you.".into();
    }
    format!("{} across {}.", parts.join(", "), plural(projects.len(), "project"))
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(folder: &str, kind: NeedKind) -> NeedItem {
        NeedItem { thread_id: String::new(), title: String::new(), folder: folder.into(), project: String::new(), agent: String::new(), age: String::new(), kind }
    }

    #[test]
    fn summary_counts_questions_reviews_and_projects() {
        let question = || NeedKind::Question { request_id: 1, text: String::new(), options: Vec::new() };
        let items = vec![item("a", question()), item("b", question()), item("a", NeedKind::Review { files: 3, added: 42, removed: 8 })];
        assert_eq!(summary_line(&items), "2 questions, 1 review across 2 projects.");
        assert_eq!(summary_line(&[]), "Nothing waits on you.");
    }
}
