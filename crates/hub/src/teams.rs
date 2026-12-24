//! Agent teams on the hub: the leader is the thread you opened, helpers are worker threads under it, and the
//! team room (data in the `team` crate) carries their talk. A post that @mentions a member wakes that member.

mod conflicts;
mod handoff;
mod inbox;
#[cfg(test)]
mod inbox_tests;
mod members;
mod notes;
mod post;
mod prompt;
mod review;
mod save;
mod start;
mod templates;

pub(crate) use inbox::{drop_delivered, offer_inbox};
pub(crate) use save::load_all;
pub use templates::{save_team_template, team_templates};

use crate::Hub;
use team::Team;

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

impl Hub {
    /// The team whose room lives in this thread (its leader thread).
    pub fn team_of_leader(&self, thread_id: &str) -> Option<&Team> {
        self.teams.iter().find(|team| team.leader_thread_id == thread_id)
    }

    /// The team this thread belongs to as leader or active helper.
    pub fn team_of_thread(&self, thread_id: &str) -> Option<&Team> {
        self.team_index_of_thread(thread_id).map(|team_index| &self.teams[team_index])
    }

    pub(crate) fn team_index_of_thread(&self, thread_id: &str) -> Option<usize> {
        self.teams.iter().position(|team| team.has_thread(thread_id))
    }

    /// A team by id, else the caller thread's team.
    pub(crate) fn team_index_for(&self, team_id: Option<&str>, caller_thread: Option<&str>) -> Option<usize> {
        match team_id.filter(|id| !id.is_empty()) {
            Some(team_id) => self.teams.iter().position(|team| team.id == team_id || team.leader_thread_id == team_id),
            None => caller_thread.and_then(|thread_id| self.team_index_of_thread(thread_id)),
        }
    }

    pub(crate) fn save_team(&self, team_index: usize) {
        if let Some(team) = self.teams.get(team_index) {
            save::save_team(team);
        }
    }

    /// The leader thread was deleted: the team and its file go too. Helpers stay as plain threads.
    pub(crate) fn forget_team_of_thread(&mut self, thread_id: &str) {
        let Some(team_index) = self.teams.iter().position(|team| team.leader_thread_id == thread_id) else { return };
        let team = self.teams.remove(team_index);
        save::delete_team_file(&team.id);
    }

    /// You read the room: its posts count as seen.
    pub(crate) fn team_mark_seen(&mut self, team_id: &str) -> serde_json::Value {
        let Some(team_index) = self.team_index_for(Some(team_id), None) else { return crate::calls::error("no such team") };
        self.teams[team_index].mark_seen();
        self.save_team(team_index);
        serde_json::json!({ "teamId": self.teams[team_index].id, "seen": true })
    }
}
