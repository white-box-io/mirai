//! The sidebar's projects and their threads as plain data, copied out of the hub under a short lock.

use agent::thread::Thread;
use hub::Hub;

use super::ages;
use super::thread_status::{RowPhase, last_active_unix, last_step, row_phase};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadRowData {
    pub id: String,
    pub title: String,
    pub folder: String,
    pub project_name: String,
    /// The ring and, when it matters, the coloured word on the second line.
    pub phase: RowPhase,
    pub last_step: String,
    pub age: String,
    pub updated_unix: u64,
    /// "Codex 03 · gpt-5.5".
    pub agent: String,
    /// "codex": picks the logo.
    pub provider: String,
    /// The branch of the worktree the thread runs in, when it has its own.
    pub worktree: Option<String>,
    pub unread: bool,
    pub pinned: bool,
    pub group_id: Option<String>,
    /// The groups of the thread's project, for its menu and the Projects tab headings.
    pub project_groups: Vec<hub::ThreadGroup>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectData {
    pub folder: String,
    pub name: String,
    pub folded: bool,
    /// Its open threads, newest first.
    pub threads: Vec<ThreadRowData>,
}

/// "New thread" for a thread with no title yet.
pub fn thread_title(thread: &Thread) -> String {
    let title = thread.title.trim();
    if title.is_empty() { "New thread".into() } else { title.to_string() }
}

/// `Codex 03 · someone@mail.com` → `Codex 03`: names never show the email.
pub fn short_account_name(display_name: &str) -> String {
    display_name.split(" · ").next().unwrap_or(display_name).to_string()
}

/// The account's short name: "Codex 03".
pub fn account_name(hub: &Hub, thread: &Thread) -> String {
    short_account_name(&hub.agent_name(thread.agent_index))
}

/// The account, and the model when the session has one: "Codex 03 · gpt-5.5".
pub fn agent_label(hub: &Hub, thread: &Thread) -> String {
    let name = account_name(hub, thread);
    match thread.model.as_deref().filter(|model| !model.is_empty()) {
        Some(model) => format!("{name} · {}", model.rsplit('/').next().unwrap_or(model)),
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
        phase: row_phase(thread),
        last_step: last_step(thread),
        age: ages::age_of(updated_unix),
        updated_unix,
        agent: agent_label(hub, thread),
        provider: hub.pool.agent(thread.agent_index).spec.provider.clone(),
        worktree: None,
        unread: thread.is_unread(),
        pinned: thread.pinned,
        group_id: thread.group_id.clone(),
        project_groups: hub.groups_for(&thread.cwd),
    }
}

/// A worktree folder made by New worktree sits beside its project as `<project>-wt-<branch>`: the project's
/// folder and the branch part, when `folder` is one of `projects`' worktrees.
pub fn worktree_parent<'a>(folder: &str, projects: &'a [String]) -> Option<(&'a str, String)> {
    let path = std::path::Path::new(folder);
    let (parent, name) = (path.parent()?, path.file_name()?.to_string_lossy().into_owned());
    projects.iter().find_map(|project| {
        let project_path = std::path::Path::new(project);
        let prefix = format!("{}-wt-", project_path.file_name()?.to_string_lossy());
        let branch = name.strip_prefix(&prefix).filter(|branch| !branch.is_empty())?;
        (project_path.parent()? == parent).then(|| (project.as_str(), branch.to_string()))
    })
}

/// Threads of worktree projects move under their main project, marked with the branch.
fn nest_worktrees(groups: Vec<ProjectData>) -> Vec<ProjectData> {
    let folders: Vec<String> = groups.iter().map(|group| group.folder.clone()).collect();
    let mut kept: Vec<ProjectData> = Vec::new();
    let mut moved: Vec<(String, Vec<ThreadRowData>)> = Vec::new();
    for group in groups {
        match worktree_parent(&group.folder, &folders) {
            Some((parent, branch)) => {
                let threads = group.threads.into_iter().map(|mut thread| {
                    thread.worktree = Some(branch.clone());
                    thread
                });
                moved.push((parent.to_string(), threads.collect()));
            }
            None => kept.push(group),
        }
    }
    for (parent, threads) in moved {
        if let Some(group) = kept.iter_mut().find(|group| group.folder == parent) {
            group.threads.extend(threads);
            group.threads.sort_by(|a, b| b.updated_unix.cmp(&a.updated_unix));
        }
    }
    kept
}

/// Every project of every workspace with its own threads, newest first. Workers started by another thread
/// show in that thread's panel, not here.
pub fn projects(hub: &Hub) -> Vec<ProjectData> {
    let groups = hub
        .all_project_groups()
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
        .collect();
    nest_worktrees(groups)
}

/// The project name a folder shows under ("mirai"), else the folder's last part.
pub fn project_name(hub: &Hub, folder: &str) -> String {
    hub.project_for_folder(folder).map(|(_, name)| name).unwrap_or_else(|| agent::projects::short_folder_name(folder))
}

/// Threads running right now, workers included.
pub fn running_agents(hub: &Hub) -> usize {
    hub.threads.iter().filter(|thread| row_phase(thread) == RowPhase::Working).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn worktree_folders_find_their_project() {
        let projects = vec![r"F:\work\mirai".to_string(), r"F:\work\shop".to_string()];
        assert_eq!(worktree_parent(r"F:\work\mirai-wt-mirai-fix-tabs", &projects), Some((r"F:\work\mirai", "mirai-fix-tabs".to_string())));
        assert_eq!(worktree_parent(r"F:\work\mirai", &projects), None);
        assert_eq!(worktree_parent(r"F:\other\mirai-wt-x", &projects), None);
    }

    #[::core::prelude::v1::test]
    fn account_names_drop_the_email() {
        assert_eq!(short_account_name("Codex 03 · someone@example.com"), "Codex 03");
        assert_eq!(short_account_name("kiro"), "kiro");
    }
}
