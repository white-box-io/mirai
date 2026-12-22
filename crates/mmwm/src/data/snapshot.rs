//! What the window shows from the hub, rebuilt when the hub changes (not on every frame).

use hub::Hub;

use super::needs_you::{NeedItem, needs_you_items};
use super::projects::{ProjectData, ThreadRowData, project_name, projects, row_of, running_agents};
use super::quota::{QuotaRow, quota_rows};

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub projects: Vec<ProjectData>,
    pub needs_you: Vec<NeedItem>,
    pub quota: Vec<QuotaRow>,
    pub running_agents: usize,
    /// Every thread you started, archived ones too, newest first (History page).
    pub history: Vec<(ThreadRowData, bool)>,
}

impl Snapshot {
    pub fn read(hub: &Hub) -> Self {
        Self { projects: projects(hub), needs_you: needs_you_items(hub), quota: quota_rows(hub), running_agents: running_agents(hub), history: history(hub) }
    }

    pub fn thread_row(&self, thread_id: &str) -> Option<&ThreadRowData> {
        self.projects.iter().flat_map(|project| project.threads.iter()).find(|row| row.id == thread_id)
    }

    pub fn project(&self, folder: &str) -> Option<&ProjectData> {
        self.projects.iter().find(|project| agent::projects::same_folder(&project.folder, folder))
    }
}

fn history(hub: &Hub) -> Vec<(ThreadRowData, bool)> {
    let mut rows: Vec<(ThreadRowData, bool)> =
        hub.threads.iter().filter(|thread| thread.parent_thread_id.is_none()).map(|thread| (row_of(hub, thread, &project_name(hub, &thread.cwd)), thread.archived)).collect();
    rows.sort_by(|(left, _), (right, _)| right.updated_unix.cmp(&left.updated_unix));
    rows
}
