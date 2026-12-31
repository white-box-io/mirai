//! An agent team: one leader thread, helper threads under it, and the team room where they all talk with you.
//! The hub owns the teams and does the agent work; this crate only keeps the data and its rules.

mod events;
mod growth;
mod hues;
mod loop_guard;
mod mentions;
mod notes;
mod room;
mod templates;

pub use events::finding_counts;
pub use growth::{DEFAULT_MAX_SIZE, Growth};
pub use hues::{YOU_HUE, avatar_colors, avatar_colors_light, hue_for_member, oklch_to_rgb};
pub use loop_guard::AGENT_WAKES_BEFORE_PAUSE;
pub use mentions::{ALL as MENTION_ALL, mentioned_names, role_tag};
pub use notes::{NOTES_CHAR_CAP, NOTES_SOFT_CAP, NoteKind, TeamNote, notes_block};
pub use room::{FileStat, Finding, MAX_ROOM_POSTS, PostKind, RequestStatus, RoomPost, Severity, TURN_POST_CHARS, short_post};
pub use templates::{BLANK as BLANK_TEMPLATE, TeamTemplate, TemplateRole, built_in_templates, template_file_stem};

use serde::{Deserialize, Serialize};

/// The name your posts carry in the room.
pub const YOU: &str = "You";
/// The name of notes Mirai itself writes in the room (joins, pauses).
pub const MIRAI: &str = "Mirai";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    /// Shown in the room and used for @mentions. Unique in the team, case-insensitive.
    pub name: String,
    /// One or two words: "Leader", "API", "Tester".
    pub role: String,
    /// The member's thread. The leader's is the team's thread; a helper's is a worker under it.
    pub thread_id: String,
    pub agent_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// OKLCH hue in degrees for the avatar and name colour.
    pub hue: f32,
    #[serde(default)]
    pub leader: bool,
    /// Taken off the team: kept for the room's history, no longer woken.
    #[serde(default)]
    pub removed: bool,
    /// The team's notes version this member last read (0 = never: it gets the full list).
    #[serde(default)]
    pub notes_version: u64,
}

/// A member someone asks for: at the start, or later by the leader. `agent_id` None or "auto" = the best free account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MemberSpec {
    pub name: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Thinking level; None = the account's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The member's part of the work.
    pub task: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    /// The thread you opened; the room lives inside it.
    pub leader_thread_id: String,
    pub task: String,
    pub growth: Growth,
    pub max_size: usize,
    pub members: Vec<Member>,
    pub room: Vec<RoomPost>,
    #[serde(default)]
    pub next_post_id: u64,
    /// Agent-to-agent wakes since your last post; see `loop_guard`.
    #[serde(default)]
    pub agent_wakes_since_you: u32,
    /// The loop guard stopped wakes until you post.
    #[serde(default)]
    pub paused: bool,
    /// Room posts you have seen (the bar's "new" count and sounds).
    #[serde(default)]
    pub seen_post_id: u64,
    /// Shared notes (decisions, facts, to-dos), removed ones kept as tombstones for a while.
    #[serde(default)]
    pub notes: Vec<TeamNote>,
    /// Bumped on every note change.
    #[serde(default)]
    pub notes_version: u64,
    /// Started from "New team" with no task: the leader and helpers start on your first message in the room.
    #[serde(default)]
    pub waiting_for_first_message: bool,
    /// Helpers to start with your first message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_members: Vec<MemberSpec>,
    /// Files a running member is editing, and who waits for them (the conflict guard). Not saved.
    #[serde(skip)]
    pub claims: Vec<FileClaim>,
}

/// One file a member is editing in its current turn; `waiting` members were paused on it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileClaim {
    /// Normalized path (as the thread records edits).
    pub file: String,
    pub holder: String,
    pub waiting: Vec<String>,
}

impl Team {
    pub fn new(id: impl Into<String>, leader: Member, task: impl Into<String>, growth: Growth, max_size: usize) -> Self {
        let leader = Member { leader: true, ..leader };
        Self {
            id: id.into(),
            leader_thread_id: leader.thread_id.clone(),
            task: task.into(),
            growth,
            max_size: max_size.max(1),
            members: vec![leader],
            room: Vec::new(),
            next_post_id: 1,
            agent_wakes_since_you: 0,
            paused: false,
            seen_post_id: 0,
            notes: Vec::new(),
            notes_version: 0,
            waiting_for_first_message: false,
            pending_members: Vec::new(),
            claims: Vec::new(),
        }
    }

    pub fn active_members(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|member| !member.removed)
    }

    pub fn leader(&self) -> Option<&Member> {
        self.members.iter().find(|member| member.leader)
    }

    pub fn member_by_name(&self, name: &str) -> Option<&Member> {
        self.active_members().find(|member| member.name.eq_ignore_ascii_case(name.trim().trim_start_matches('@')))
    }

    pub fn member_by_thread(&self, thread_id: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.thread_id == thread_id)
    }

    pub fn has_thread(&self, thread_id: &str) -> bool {
        self.member_by_thread(thread_id).is_some_and(|member| !member.removed)
    }

    /// A name for a new member: the asked one when free, else with a number after it ("API 2").
    pub fn free_name(&self, wanted: &str) -> String {
        let base = wanted.trim().trim_start_matches('@');
        let base = if base.is_empty() || base.eq_ignore_ascii_case(YOU) || base.eq_ignore_ascii_case(MIRAI) { "Helper" } else { base };
        if self.member_by_name(base).is_none() {
            return base.to_string();
        }
        (2..).map(|number| format!("{base} {number}")).find(|name| self.member_by_name(name).is_none()).unwrap_or_default()
    }

    /// Adds a helper with the next free hue. Returns its name, or why it may not join.
    pub fn add_member(&mut self, wanted_name: &str, role: &str, thread_id: String, agent_id: String, model: Option<String>) -> Result<String, String> {
        if !self.has_room_for_one_more() {
            return Err(format!("the team is full ({} members)", self.max_size));
        }
        let name = self.free_name(wanted_name);
        let hue = hue_for_member(self.members.len());
        let role = if role.trim().is_empty() { "Helper".to_string() } else { role.trim().to_string() };
        self.members.push(Member { name: name.clone(), role, thread_id, agent_id, model, hue, leader: false, removed: false, notes_version: 0 });
        Ok(name)
    }

    pub fn remove_member(&mut self, name: &str) -> Option<Member> {
        let member = self.members.iter_mut().find(|member| !member.removed && !member.leader && member.name.eq_ignore_ascii_case(name.trim().trim_start_matches('@')))?;
        member.removed = true;
        Some(member.clone())
    }

    pub fn has_room_for_one_more(&self) -> bool {
        self.active_members().count() < self.max_size
    }

    /// Names that can be @mentioned: every active member and you.
    pub fn mention_names(&self) -> Vec<String> {
        self.active_members().map(|member| member.name.clone()).chain(std::iter::once(YOU.to_string())).collect()
    }

    /// Posts a message and returns its id. Mentions are read from the text (@all and @role expanded).
    pub fn post(&mut self, from: &str, text: &str, at: u64) -> u64 {
        self.post_reply(from, text, None, at)
    }

    /// A message that answers `reply_to` (a reply to a reply hangs under the same top post). An unknown id is dropped.
    pub fn post_reply(&mut self, from: &str, text: &str, reply_to: Option<u64>, at: u64) -> u64 {
        let mut post = RoomPost::new(from, text.trim(), PostKind::Message, at);
        post.mentions = self.expand_mentions(text, from);
        post.reply_to = reply_to.and_then(|id| self.thread_root(id));
        self.push(post)
    }

    /// The top post of the thread a post sits in (itself when it is not a reply).
    pub fn thread_root(&self, id: u64) -> Option<u64> {
        let post = self.room.iter().find(|post| post.id == id)?;
        Some(post.reply_to.unwrap_or(post.id))
    }

    /// Replies hanging under a top post, oldest first.
    pub fn replies_to(&self, id: u64) -> impl Iterator<Item = &RoomPost> {
        self.room.iter().filter(move |post| post.reply_to == Some(id))
    }

    pub fn note(&mut self, text: &str, at: u64) -> u64 {
        self.push(RoomPost::new(MIRAI, text, PostKind::Note, at))
    }

    pub fn push(&mut self, mut post: RoomPost) -> u64 {
        post.id = self.next_post_id.max(1);
        self.next_post_id = post.id + 1;
        let id = post.id;
        room::push_capped(&mut self.room, post);
        id
    }

    pub fn post_mut(&mut self, id: u64) -> Option<&mut RoomPost> {
        self.room.iter_mut().find(|post| post.id == id)
    }

    /// Room posts after `since` (an id), oldest first.
    pub fn posts_after(&self, since: u64) -> impl Iterator<Item = &RoomPost> {
        self.room.iter().filter(move |post| post.id > since)
    }

    /// Your answer on a request card. Approving a full team declines the card with the reason instead.
    /// Ok(Some(spec)) = start this member; Ok(None) = declined; Err = no waiting request with that id.
    pub fn answer_request(&mut self, post_id: u64, approve: bool) -> Result<Option<MemberSpec>, String> {
        let full = !self.has_room_for_one_more();
        let max_size = self.max_size;
        let post = self.post_mut(post_id).ok_or("no such request")?;
        let PostKind::AddRequest { name, role, agent_id, model, task, status } = &mut post.kind else { return Err("that post is not a request".into()) };
        if *status != RequestStatus::Waiting {
            return Err("that request was already answered".into());
        }
        let spec = MemberSpec { name: name.clone(), role: role.clone(), agent_id: agent_id.clone(), model: model.clone(), effort: None, task: task.clone() };
        let starts = approve && !full;
        *status = if starts { RequestStatus::Approved } else { RequestStatus::Declined };
        self.you_posted();
        if approve && full {
            self.note(&format!("{} was not added: the team is full ({max_size} members).", spec.name), 0);
        }
        Ok(starts.then_some(spec))
    }

    /// A request that was approved but whose member could not start goes back to declined.
    pub fn decline_request(&mut self, post_id: u64) {
        if let Some(PostKind::AddRequest { status, .. }) = self.post_mut(post_id).map(|post| &mut post.kind) {
            *status = RequestStatus::Declined;
        }
    }

    /// Approval cards still waiting for you.
    pub fn waiting_requests(&self) -> usize {
        self.room.iter().filter(|post| matches!(post.kind, PostKind::AddRequest { status: RequestStatus::Waiting, .. })).count()
    }

    /// Approval cards waiting, plus members who @mentioned you since your last post ("1 waits for you").
    pub fn waits_for_you(&self) -> usize {
        let your_last = self.room.iter().rev().find(|post| post.from == YOU).map(|post| post.id).unwrap_or(0);
        let mut askers: Vec<&str> = self.posts_after(your_last).filter(|post| post.from != YOU && post.mentions_name(YOU)).map(|post| post.from.as_str()).collect();
        askers.sort_unstable();
        askers.dedup();
        askers.len() + self.waiting_requests()
    }

    pub fn unseen_posts(&self) -> usize {
        self.room.iter().filter(|post| post.id > self.seen_post_id && post.from != YOU).count()
    }

    pub fn mark_seen(&mut self) {
        self.seen_post_id = self.next_post_id.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests;
