//! Shared notes on the hub: members add them over MCP, you add and remove them in the Notes tab. A member reads the
//! full list on its first turn, then only what changed; a new decision also reaches busy members mid-turn.

use agent::thread::LiveItem;
use serde_json::{Value, json};
use team::{NoteKind, YOU, notes_block};

use super::now;
use crate::Hub;
use crate::calls::error;

impl Hub {
    /// The writer's name: a member for an agent thread, "You" for you. Err when the thread is not in that team.
    fn note_writer(&self, team_index: usize, caller_thread: Option<&str>) -> Result<String, Value> {
        match caller_thread {
            None => Ok(YOU.to_string()),
            Some(thread_id) => match self.teams[team_index].member_by_thread(thread_id).filter(|member| !member.removed) {
                Some(member) => Ok(member.name.clone()),
                None => Err(error("this thread is not a member of that team")),
            },
        }
    }

    pub(crate) fn team_note_add(&mut self, team_id: Option<String>, caller_thread: Option<String>, kind: NoteKind, text: String, owner: Option<String>) -> Value {
        let Some(team_index) = self.team_index_for(team_id.as_deref(), caller_thread.as_deref()) else { return error("not in a team: team_note_add works only from a team thread") };
        if text.trim().is_empty() {
            return error("text is required");
        }
        let author = match self.note_writer(team_index, caller_thread.as_deref()) {
            Ok(author) => author,
            Err(problem) => return problem,
        };
        let note_id = self.teams[team_index].add_note(kind, &text, &author, owner, now());
        if kind == NoteKind::Decision {
            self.push_decision_to_busy_members(team_index, &author, &text);
        }
        self.save_team(team_index);
        let over_cap = self.teams[team_index].notes_over_cap();
        json!({ "noteId": note_id, "notes": self.teams[team_index].live_notes().count(), "overCap": over_cap })
    }

    pub(crate) fn team_note_done(&mut self, team_id: Option<String>, caller_thread: Option<String>, note_id: u64, done: bool) -> Value {
        let Some(team_index) = self.team_index_for(team_id.as_deref(), caller_thread.as_deref()) else { return error("not in a team") };
        if !self.teams[team_index].set_note_done(note_id, done) {
            return error(format!("no note #{note_id}"));
        }
        self.save_team(team_index);
        json!({ "noteId": note_id, "done": done })
    }

    pub(crate) fn team_note_remove(&mut self, team_id: Option<String>, caller_thread: Option<String>, note_id: u64) -> Value {
        let Some(team_index) = self.team_index_for(team_id.as_deref(), caller_thread.as_deref()) else { return error("not in a team") };
        if !self.teams[team_index].remove_note(note_id) {
            return error(format!("no note #{note_id}"));
        }
        let _ = self.teams[team_index].prune_removed_notes();
        self.save_team(team_index);
        json!({ "noteId": note_id, "removed": true })
    }

    /// A decision reaches running members at their next tool step (live inbox only: it never wakes an idle member).
    /// A member that had read every earlier note then counts it as read, so its next turn doesn't repeat it.
    fn push_decision_to_busy_members(&mut self, team_index: usize, author: &str, text: &str) {
        let line = format!("Team decision by {author}: {}", text.trim());
        let version = self.teams[team_index].notes_version;
        let targets: Vec<(String, String)> =
            self.teams[team_index].active_members().filter(|member| !member.name.eq_ignore_ascii_case(author)).map(|member| (member.name.clone(), member.thread_id.clone())).collect();
        for (name, thread_id) in targets {
            let Some(thread_index) = self.thread_index_of(&thread_id) else { continue };
            let thread = &mut self.threads[thread_index];
            if !thread.is_busy() || thread.session_id.is_none() {
                continue;
            }
            thread.live_inbox.push(LiveItem { text: line.clone(), from_team: true });
            if let Some(session_id) = thread.session_id.clone() {
                super::inbox::rewrite_inbox_file(&session_id, &thread.live_inbox);
            }
            self.teams[team_index].mark_pushed_note_read(&name, version);
        }
    }

    /// The notes block for a member's next turn (full on its first read, else only changes), and marks them read.
    /// None for a thread outside a team or when nothing changed.
    pub(crate) fn take_team_notes_for(&mut self, thread_index: usize) -> Option<String> {
        let thread_id = self.threads[thread_index].id.clone();
        let team_index = self.team_index_of_thread(&thread_id)?;
        let team = &self.teams[team_index];
        let member = team.member_by_thread(&thread_id)?.clone();
        let notes = team.notes_for_member(&member.name, member.notes_version);
        let block = notes_block(&notes, member.notes_version == 0, team.notes_over_cap(), member.leader);
        let version = team.notes_version;
        let mut changed = false;
        if let Some(entry) = self.teams[team_index].members.iter_mut().find(|entry| entry.thread_id == thread_id && entry.notes_version != version) {
            entry.notes_version = version;
            changed = true;
        }
        changed |= self.teams[team_index].prune_removed_notes();
        if changed {
            self.save_team(team_index);
        }
        block
    }
}
