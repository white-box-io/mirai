//! The lists behind the sidebar's three tabs. Running shows open threads used in the last two days (or opened
//! again from Projects); Projects holds every open thread; Archived holds the rest.

use std::collections::HashSet;

use hub::Hub;

use super::projects::{ProjectData, ThreadRowData, project_name, row_of};
use super::thread_status::RowPhase;

/// Running lists a thread this long after its last use.
const RECENT_FOR: u64 = 2 * 24 * 60 * 60;

/// Running's groups without the pinned threads, and how many older threads only Projects lists.
pub fn running_groups(projects: &[ProjectData], brought_back: &HashSet<String>, now: u64) -> (Vec<ProjectData>, usize) {
    let is_running = |thread: &ThreadRowData| now.saturating_sub(thread.updated_unix) < RECENT_FOR || thread.phase == RowPhase::Working || brought_back.contains(&thread.id);
    let mut older = 0;
    let mut groups = Vec::new();
    for project in projects {
        let (recent, old): (Vec<_>, Vec<_>) = project.threads.iter().filter(|thread| !thread.pinned).cloned().partition(is_running);
        older += old.len();
        if !recent.is_empty() {
            groups.push(ProjectData { threads: recent, ..project.clone() });
        }
    }
    (groups, older)
}

/// Pinned threads show once, on top of Running, as in the main window.
pub fn pinned_threads(projects: &[ProjectData]) -> Vec<ThreadRowData> {
    projects.iter().flat_map(|project| project.threads.iter()).filter(|thread| thread.pinned).cloned().collect()
}

/// Archived threads by project, the newest project first.
pub fn archived_groups(hub: &Hub) -> Vec<ProjectData> {
    let mut threads: Vec<ThreadRowData> =
        hub.threads.iter().filter(|thread| thread.archived && thread.parent_thread_id.is_none()).map(|thread| row_of(hub, thread, &project_name(hub, &thread.cwd))).collect();
    threads.sort_by(|left, right| right.updated_unix.cmp(&left.updated_unix));
    let mut groups: Vec<ProjectData> = Vec::new();
    for thread in threads {
        match groups.iter_mut().find(|group| group.name == thread.project_name) {
            Some(group) => group.threads.push(thread),
            None => groups.push(ProjectData { folder: thread.folder.clone(), name: thread.project_name.clone(), folded: false, threads: vec![thread] }),
        }
    }
    groups
}

/// "3 open", "1 working", "2 to review", "1 asks", "1 failed": each with its state, zero ones left out.
pub fn project_counts(project: &ProjectData) -> Vec<(String, Option<RowPhase>)> {
    let count = |phase: RowPhase| project.threads.iter().filter(|thread| thread.phase == phase).count();
    let mut parts = vec![(format!("{} open", project.threads.len()), None)];
    for (phase, words) in [(RowPhase::Question, "asks"), (RowPhase::Working, "working"), (RowPhase::Review, "to review"), (RowPhase::Failed, "failed")] {
        let count = count(phase);
        if count > 0 {
            parts.push((format!("{count} {words}"), Some(phase)));
        }
    }
    parts
}

/// The age of the project's newest thread.
pub fn project_age(project: &ProjectData) -> String {
    project.threads.iter().max_by_key(|thread| thread.updated_unix).map(|thread| thread.age.clone()).unwrap_or_default()
}

/// "4 older in Projects".
pub fn older_label(older: usize) -> String {
    format!("{older} older in Projects")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 10_000_000;

    fn row(id: &str, days_old: u64) -> ThreadRowData {
        ThreadRowData { id: id.into(), updated_unix: NOW - days_old * 86_400, phase: RowPhase::Done, ..Default::default() }
    }

    fn ids(groups: &[ProjectData]) -> Vec<&str> {
        groups.iter().flat_map(|group| group.threads.iter()).map(|thread| thread.id.as_str()).collect()
    }

    #[::core::prelude::v1::test]
    fn running_keeps_two_days_and_what_you_brought_back() {
        let projects = vec![ProjectData { threads: vec![row("today", 0), row("old", 3), row("back", 9)], ..Default::default() }];
        let (groups, older) = running_groups(&projects, &HashSet::from(["back".to_string()]), NOW);
        assert_eq!(ids(&groups), ["today", "back"]);
        assert_eq!(older, 1);
    }

    #[::core::prelude::v1::test]
    fn projects_with_nothing_recent_leave_running() {
        let projects = vec![ProjectData { threads: vec![row("old", 3)], ..Default::default() }];
        let (groups, older) = running_groups(&projects, &HashSet::new(), NOW);
        assert!(groups.is_empty());
        assert_eq!(older, 1);
    }

    #[::core::prelude::v1::test]
    fn counts_name_only_what_is_there() {
        let mut working = row("a", 0);
        working.phase = RowPhase::Working;
        let project = ProjectData { threads: vec![working, row("b", 0)], ..Default::default() };
        let words: Vec<String> = project_counts(&project).into_iter().map(|(text, _)| text).collect();
        assert_eq!(words, ["2 open", "1 working"]);
    }
}
