//! What the window's frame shows from the hub: the sidebar, the tabs and what waits on you. Rebuilt when the
//! hub changes, and compared with the last one, so only the parts that really changed are drawn again.

use std::collections::HashSet;

use hub::Hub;

use super::needs_you::{NeedItem, needs_you_items};
use super::projects::{ProjectData, ThreadRowData, projects, running_agents, thread_title};
use super::sidebar_lists::{archived_groups, pinned_threads, running_groups};
use super::thread_status::{RowPhase, row_phase};

/// One tab in the title bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabData {
    pub id: String,
    pub title: String,
    pub phase: RowPhase,
    pub unread: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub pinned: Vec<ThreadRowData>,
    /// The Running tab, by project, without the pinned threads.
    pub running: Vec<ProjectData>,
    /// Open threads too old for Running.
    pub older: usize,
    /// Every project with all its open threads.
    pub projects: Vec<ProjectData>,
    pub archived: Vec<ProjectData>,
    pub needs_you: Vec<NeedItem>,
    pub running_agents: usize,
    pub tabs: Vec<TabData>,
}

impl Snapshot {
    /// `open_tabs` are thread ids in tab order; `brought_back` are older threads opened again from Projects.
    pub fn read(hub: &Hub, open_tabs: &[String], brought_back: &HashSet<String>) -> Self {
        let projects = projects(hub);
        let (running, older) = running_groups(&projects, brought_back, agent::quota::now_seconds());
        Self {
            pinned: pinned_threads(&projects),
            running,
            older,
            projects,
            archived: archived_groups(hub),
            needs_you: needs_you_items(hub),
            running_agents: running_agents(hub),
            tabs: tabs(hub, open_tabs),
        }
    }

    /// Every open thread of every project.
    pub fn threads(&self) -> impl Iterator<Item = &ThreadRowData> {
        self.projects.iter().flat_map(|project| project.threads.iter())
    }

    pub fn archived_threads(&self) -> impl Iterator<Item = &ThreadRowData> {
        self.archived.iter().flat_map(|project| project.threads.iter())
    }

    /// How many threads each sidebar tab holds: Projects counts projects.
    pub fn tab_counts(&self) -> [usize; 3] {
        let running = self.pinned.len() + self.running.iter().map(|project| project.threads.len()).sum::<usize>();
        [self.projects.len(), running, self.archived_threads().count()]
    }

    /// The sidebar draws the same.
    pub fn same_sidebar(&self, other: &Self) -> bool {
        self.projects == other.projects
            && self.running == other.running
            && self.archived == other.archived
            && self.running_agents == other.running_agents
            && self.needs_you.len() == other.needs_you.len()
    }
}

pub fn tabs(hub: &Hub, open_tabs: &[String]) -> Vec<TabData> {
    open_tabs
        .iter()
        .filter_map(|thread_id| hub.thread(thread_id))
        .map(|thread| TabData { id: thread.id.clone(), title: thread_title(thread), phase: row_phase(thread), unread: thread.is_unread() })
        .collect()
}
