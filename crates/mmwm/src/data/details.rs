//! The right panel's Details tab for one thread: project, branch, status, workers, changes and activity.

use agent::thread::{ChatItem, Review, Thread};
use hub::Hub;

use super::projects::{agent_label, project_name, thread_title};
use super::thread_status::{ThreadStatus, last_active_unix, status_of};
use super::ages;

const ACTIVITY_SHOWN: usize = 8;

#[derive(Clone, Debug)]
pub struct WorkerRow {
    pub thread_id: String,
    pub name: String,
    pub agent: String,
    /// "done", "working", "needs you", "failed".
    pub word: &'static str,
    pub status: ThreadStatus,
}

#[derive(Clone, Debug)]
pub struct ChangeRow {
    pub path: String,
    pub file_name: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Debug)]
pub struct ActivityRow {
    pub time: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct DetailsData {
    pub project: String,
    pub branch: Option<String>,
    pub status: ThreadStatus,
    pub workers: Vec<WorkerRow>,
    pub changes: Vec<ChangeRow>,
    pub added: usize,
    pub removed: usize,
    pub activity: Vec<ActivityRow>,
}

/// "main" from `.git/HEAD`, or the short hash of a detached HEAD. In a worktree `.git` is a file that
/// points at the worktree's own git folder ("gitdir: ...").
pub fn read_branch(folder: &str) -> Option<String> {
    let dot_git = std::path::Path::new(folder).join(".git");
    let git_dir = match std::fs::read_to_string(&dot_git) {
        Ok(pointer) => std::path::PathBuf::from(pointer.trim().strip_prefix("gitdir:")?.trim()),
        Err(_) => dot_git,
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(branch) => Some(branch.to_string()),
        None => (head.len() >= 7).then(|| head[..7].to_string()),
    }
}

pub fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

fn worker_word(worker: &Thread) -> (&'static str, ThreadStatus) {
    let status = status_of(worker);
    let word = match status {
        ThreadStatus::Idle if worker.turns > 0 => "done",
        other => other.word(),
    };
    (word, status)
}

/// Workers this thread started.
pub fn worker_count(hub: &Hub, thread_id: &str) -> usize {
    hub.threads.iter().filter(|thread| thread.parent_thread_id.as_deref() == Some(thread_id)).count()
}

fn worker_rows(hub: &Hub, thread_id: &str) -> Vec<WorkerRow> {
    hub.threads
        .iter()
        .filter(|thread| thread.parent_thread_id.as_deref() == Some(thread_id))
        .map(|worker| {
            let (word, status) = worker_word(worker);
            WorkerRow { thread_id: worker.id.clone(), name: thread_title(worker), agent: agent_label(hub, worker), word, status }
        })
        .collect()
}

fn change_rows(thread: &Thread) -> Vec<ChangeRow> {
    thread.changes.iter().map(|change| ChangeRow { path: change.path.clone(), file_name: file_name(&change.path), added: change.added, removed: change.removed }).collect()
}

/// Your messages, workers starting and finishing, and what waits on you, oldest first, the last few kept.
fn activity_rows(hub: &Hub, thread: &Thread) -> Vec<ActivityRow> {
    let mut events: Vec<(u64, String)> = Vec::new();
    for (position, (index, sent)) in thread.sent_at.iter().enumerate() {
        let text = if position == 0 { "Thread started".to_string() } else { message_event(thread, *index) };
        events.push((*sent, text));
    }
    for worker in hub.threads.iter().filter(|worker| worker.parent_thread_id.as_deref() == Some(thread.id.as_str())) {
        let name = thread_title(worker);
        if let Some(started) = worker.sent_at.values().next() {
            events.push((*started, format!("{name} started")));
        }
        if worker_word(worker).0 == "done" {
            events.push((last_active_unix(worker), format!("{name} done")));
        }
    }
    let now = last_active_unix(thread);
    if thread.pending_permission.is_some() {
        events.push((now, "Asked you a question".into()));
    }
    if thread.review == Review::Waiting {
        events.push((now, "Review ready".into()));
    }
    events.sort_by_key(|(time, _)| *time);
    let skip = events.len().saturating_sub(ACTIVITY_SHOWN);
    events.into_iter().skip(skip).map(|(time, text)| ActivityRow { time: ages::short_clock(time), text }).collect()
}

fn message_event(thread: &Thread, index: usize) -> String {
    match thread.items.get(index) {
        Some(ChatItem::User(text)) => format!("You: {}", text.lines().next().unwrap_or_default().chars().take(40).collect::<String>()),
        _ => "Message sent".into(),
    }
}

pub fn details(hub: &Hub, thread: &Thread) -> DetailsData {
    let changes = change_rows(thread);
    DetailsData {
        project: project_name(hub, &thread.cwd),
        branch: read_branch(&thread.cwd),
        status: status_of(thread),
        workers: worker_rows(hub, &thread.id),
        added: changes.iter().map(|change| change.added).sum(),
        removed: changes.iter().map(|change| change.removed).sum(),
        changes,
        activity: activity_rows(hub, thread),
    }
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn file_name_takes_the_last_part() {
        assert_eq!(file_name("crates/workspace/src/activity_bar.rs"), "activity_bar.rs");
        assert_eq!(file_name("C:\\a\\b.rs"), "b.rs");
    }
}
