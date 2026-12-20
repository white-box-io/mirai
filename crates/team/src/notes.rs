//! Shared notes: the team's memory (decisions, facts, to-dos). Every change bumps the team's notes version, so a
//! member is sent only what changed since its last read (decisions.md, 2026-12-20 "Shared notes").

use serde::{Deserialize, Serialize};

use crate::Team;

/// Notes kept before the leader is told to merge old ones.
pub const NOTES_SOFT_CAP: usize = 40;
/// About 2k tokens of note text (4 characters a token).
pub const NOTES_CHAR_CAP: usize = 8_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Decision,
    Fact,
    Todo,
}

impl NoteKind {
    /// "decision", "fact", "todo"/"to do"; anything else is a fact.
    pub fn from_label(label: &str) -> Self {
        let label = label.trim().to_lowercase().replace([' ', '-', '_'], "");
        match label.as_str() {
            "decision" | "decisions" => Self::Decision,
            "todo" | "todos" | "task" => Self::Todo,
            _ => Self::Fact,
        }
    }

    pub fn heading(self) -> &'static str {
        match self {
            Self::Decision => "Decisions",
            Self::Fact => "Facts",
            Self::Todo => "To do",
        }
    }

    pub fn picker_label(self) -> &'static str {
        match self {
            Self::Decision => "Decision",
            Self::Fact => "Fact",
            Self::Todo => "To do",
        }
    }

    pub const ALL: [NoteKind; 3] = [NoteKind::Decision, NoteKind::Fact, NoteKind::Todo];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeamNote {
    pub id: u64,
    pub kind: NoteKind,
    pub text: String,
    /// A member's name or "You".
    pub author: String,
    /// Unix seconds.
    pub at: u64,
    /// The team's notes version when this note last changed.
    pub version: u64,
    /// A to-do for one member only; others see it in the tab but are not sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default)]
    pub done: bool,
    /// Removed notes stay as tombstones until every member has read past them, so deltas can say so.
    #[serde(default)]
    pub removed: bool,
}

impl Team {
    pub fn live_notes(&self) -> impl Iterator<Item = &TeamNote> {
        self.notes.iter().filter(|note| !note.removed)
    }

    pub fn add_note(&mut self, kind: NoteKind, text: &str, author: &str, owner: Option<String>, at: u64) -> u64 {
        self.notes_version += 1;
        let id = self.notes.iter().map(|note| note.id).max().unwrap_or(0) + 1;
        let owner = owner.map(|name| name.trim().trim_start_matches('@').to_string()).filter(|name| !name.is_empty());
        self.notes.push(TeamNote { id, kind, text: text.trim().to_string(), author: author.to_string(), at, version: self.notes_version, owner, done: false, removed: false });
        id
    }

    /// Ticks a to-do (or un-ticks it). False when there is no such note.
    pub fn set_note_done(&mut self, id: u64, done: bool) -> bool {
        let version = self.notes_version + 1;
        let Some(note) = self.notes.iter_mut().find(|note| note.id == id && !note.removed) else { return false };
        note.done = done;
        note.version = version;
        self.notes_version = version;
        true
    }

    pub fn remove_note(&mut self, id: u64) -> bool {
        let version = self.notes_version + 1;
        let Some(note) = self.notes.iter_mut().find(|note| note.id == id && !note.removed) else { return false };
        note.removed = true;
        note.version = version;
        self.notes_version = version;
        true
    }

    /// A note at `version` reached this member mid-turn: count it as read, but only when the member had read
    /// everything before it, so no other unread note is skipped. True when the member's version moved.
    pub fn mark_pushed_note_read(&mut self, member: &str, version: u64) -> bool {
        let Some(entry) = self.members.iter_mut().find(|entry| !entry.removed && entry.name.eq_ignore_ascii_case(member)) else { return false };
        if entry.notes_version + 1 != version {
            return false;
        }
        entry.notes_version = version;
        true
    }

    /// Over ~40 notes or ~2k tokens: the leader should merge or remove old ones.
    pub fn notes_over_cap(&self) -> bool {
        let live: Vec<&TeamNote> = self.live_notes().collect();
        live.len() > NOTES_SOFT_CAP || live.iter().map(|note| note.text.len()).sum::<usize>() > NOTES_CHAR_CAP
    }

    /// The notes a member should be told about since `since` (0 = everything): others' to-dos are left out.
    pub fn notes_for_member(&self, member: &str, since: u64) -> Vec<&TeamNote> {
        self.notes
            .iter()
            .filter(|note| note.version > since)
            .filter(|note| since > 0 || !note.removed)
            .filter(|note| note.owner.as_deref().is_none_or(|owner| owner.eq_ignore_ascii_case(member)))
            .collect()
    }

    /// Drops tombstones every member has already read past. True when any went.
    pub fn prune_removed_notes(&mut self) -> bool {
        let oldest_read = self.active_members().map(|member| member.notes_version).min().unwrap_or(self.notes_version);
        let before = self.notes.len();
        self.notes.retain(|note| !note.removed || note.version > oldest_read);
        self.notes.len() != before
    }
}

/// The block a member reads at the start of a turn. `full` = the first read, else only what changed.
pub fn notes_block(notes: &[&TeamNote], full: bool, over_cap: bool, is_leader: bool) -> Option<String> {
    if notes.is_empty() && !(over_cap && is_leader) {
        return None;
    }
    let header = if full { "[Team notes: the team's shared memory. Follow the decisions.]" } else { "[Team notes changed since your last turn]" };
    let mut lines = vec![header.to_string()];
    for kind in NoteKind::ALL {
        for note in notes.iter().filter(|note| note.kind == kind) {
            let state = if note.removed {
                " (removed)"
            } else if note.done {
                " (done)"
            } else {
                ""
            };
            let owner = note.owner.as_deref().map(|owner| format!(" for @{owner}")).unwrap_or_default();
            lines.push(format!("- #{} {}{owner}: {}{state} ({})", note.id, kind.picker_label(), note.text, note.author));
        }
    }
    if over_cap && is_leader {
        lines.push("The notes are near their limit (~40 notes / ~2k tokens): merge or remove old ones with team_note_remove.".into());
    }
    lines.push("Add a note with team_note_add when the team decides something or learns a fact others need.".into());
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Growth, Member};

    fn team() -> Team {
        let leader = Member { name: "Leader".into(), role: "Leader".into(), thread_id: "t".into(), agent_id: "a".into(), model: None, hue: 45.0, leader: true, removed: false, notes_version: 0 };
        Team::new("team-t", leader, "x", Growth::AskFirst, 8)
    }

    #[test]
    fn a_member_gets_everything_first_then_only_changes() {
        let mut team = team();
        team.add_note(NoteKind::Decision, "cookie", "Leader", None, 1);
        team.add_note(NoteKind::Todo, "tests", "Leader", Some("Tester".into()), 1);
        assert_eq!(team.notes_for_member("API", 0).len(), 1);
        assert_eq!(team.notes_for_member("Tester", 0).len(), 2);
        let seen = team.notes_version;
        team.add_note(NoteKind::Fact, "15 min", "API", None, 2);
        assert_eq!(team.notes_for_member("API", seen).len(), 1);
    }

    #[test]
    fn removed_notes_show_in_the_delta_and_not_in_a_first_read() {
        let mut team = team();
        let id = team.add_note(NoteKind::Fact, "old", "Leader", None, 1);
        let seen = team.notes_version;
        team.remove_note(id);
        assert_eq!(team.notes_for_member("API", seen).len(), 1);
        assert!(team.notes_for_member("API", 0).is_empty());
        let block = notes_block(&team.notes_for_member("API", seen), false, false, false).unwrap();
        assert!(block.contains("(removed)"));
    }

    #[test]
    fn a_missing_note_changes_no_version() {
        let mut team = team();
        assert!(!team.set_note_done(9, true));
        assert!(!team.remove_note(9));
        assert_eq!(team.notes_version, 0);
    }

    #[test]
    fn a_pushed_decision_counts_as_read_only_for_an_up_to_date_member() {
        let mut team = team();
        team.add_member("API", "Backend", "t-api".into(), "a".into(), None).unwrap();
        team.add_member("UI", "Frontend", "t-ui".into(), "a".into(), None).unwrap();
        team.add_note(NoteKind::Fact, "15 min", "Leader", None, 1);
        team.members.iter_mut().find(|member| member.name == "API").unwrap().notes_version = 1;
        team.add_note(NoteKind::Decision, "cookie", "Leader", None, 2);
        assert!(team.mark_pushed_note_read("API", 2));
        assert!(!team.mark_pushed_note_read("UI", 2));
        let ui_version = team.member_by_name("UI").unwrap().notes_version;
        assert_eq!(team.notes_for_member("UI", ui_version).len(), 2);
        assert!(team.notes_for_member("API", 2).is_empty());
    }

    #[test]
    fn kinds_read_from_labels() {
        assert_eq!(NoteKind::from_label("To do"), NoteKind::Todo);
        assert_eq!(NoteKind::from_label("decision"), NoteKind::Decision);
        assert_eq!(NoteKind::from_label("whatever"), NoteKind::Fact);
    }
}
