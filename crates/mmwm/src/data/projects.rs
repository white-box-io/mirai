//! The sidebar's projects and their threads as plain data, copied out of the hub under a short lock.

use agent::thread::Thread;
use hub::Hub;

use super::ages;
use super::thread_status::{RowPhase, ThreadStatus, last_active_unix, last_step, row_phase, status_of};

#[derive(Clone, Debug)]
pub struct ThreadRowData {
    pub id: String,
    pub title: String,
    pub folder: String,
    pub project_name: String,
    pub status: ThreadStatus,
    /// The coloured word on the row's second line.
    pub phase: RowPhase,
    /// The latest step, after the word.
    pub last_step: String,
    /// "12m", "1h": shown when the thread is neither working nor waiting on you.
    pub age: String,
    pub updated_unix: u64,
    /// "kaggle-mini" or "codex · gpt-5.5".
    pub agent: String,
}

#[derive(Clone, Debug)]
pub struct ProjectData {
    pub folder: String,
    pub name: String,
    pub folded: bool,
    pub threads: Vec<ThreadRowData>,
}

/// "New thread" for a thread with no title yet.
pub fn thread_title(thread: &Thread) -> String {
    let title = thread.title.trim();
    if title.is_empty() { "New thread".into() } else { title.to_string() }
}

/// The account name, and the model when the session has one: "codex · gpt-5.5".
pub fn agent_label(hub: &Hub, thread: &Thread) -> String {
    let name = hub.agent_name(thread.agent_index);
    match thread.model.as_deref().filter(|model| !model.is_empty()) {
        Some(model) => format!("{name} · {model}"),
        None => name,
    }
}

pub fn row_of(hub: &Hub, thread: &Thread, project_name: &str) -> ThreadRowData {
    let updated_unix = last_active_unix(thread);
    ThreadRowData {
        id: thread.id.clone(),
        title: thread_title(thread),
        folder: thread.cwd.clone(),
        project_name: project_name.to_string(),
        status: status_of(thread),
        phase: row_phase(thread),
        last_step: last_step(thread),
        age: ages::age_of(updated_unix),
        updated_unix,
        agent: agent_label(hub, thread),
    }
}

/// Every project of every workspace with its own threads, newest first. Workers started by another thread
/// show in that thread's Details, not here.
pub fn projects(hub: &Hub) -> Vec<ProjectData> {
    hub.all_project_groups()
        .into_iter()
        .map(|group| {
            let threads = group
                .threads
                .iter()
                .filter_map(|&index| hub.threads.get(index))
                .filter(|thread| thread.parent_thread_id.is_none())
                .map(|thread| row_of(hub, thread, &group.title))
                .collect();
            let folded = hub.is_folded(&group.folder);
            ProjectData { folder: group.folder, name: group.title, folded, threads }
        })
        .collect()
}

/// The project name a folder shows under ("mirai"), else the folder's last part.
pub fn project_name(hub: &Hub, folder: &str) -> String {
    hub.project_for_folder(folder).map(|(_, name)| name).unwrap_or_else(|| agent::projects::short_folder_name(folder))
}

/// Threads running right now, workers included.
pub fn running_agents(hub: &Hub) -> usize {
    hub.threads.iter().filter(|thread| status_of(thread) == ThreadStatus::Working).count()
}
