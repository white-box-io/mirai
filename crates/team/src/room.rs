//! One line of the team room: a message, a join, a note from Mirai, a request to add a member, or an event row
//! (a hand-off, a review, a file conflict).

use serde::{Deserialize, Serialize};

pub use crate::events::{Finding, Severity};

/// Posts kept per team, in memory and in the saved file. Older ones drop off the top.
pub const MAX_ROOM_POSTS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    Waiting,
    Approved,
    Declined,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PostKind {
    Message,
    /// A member joined (the text says who and why).
    Join,
    /// Mirai's own note: a pause, a removal, a failed start.
    Note,
    /// The leader asks to add a member ("Ask me first"); you approve or decline it in the room.
    AddRequest {
        name: String,
        role: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        task: String,
        status: RequestStatus,
    },
    /// The leader moved a task from one member to another; the new owner got the history and the files.
    Handoff { task: String, from: String, to: String, reason: String, files: usize },
    /// A reviewer's findings on one file ("changes asked").
    Review { file: String, findings: Vec<Finding>, round: u32 },
    /// The reviewer approved a file after `round` rounds; `fixed` findings were fixed on the way.
    Approved { file: String, fixed: usize, round: u32 },
    /// Two members edited the same file; `waiting` is paused on it until `holder` finishes.
    Conflict { file: String, holder: String, waiting: String },
    /// `holder` finished with the file; `waiting` may go on.
    Released { file: String, holder: String, waiting: String },
}

/// One file a turn changed, with its line counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStat {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomPost {
    pub id: u64,
    /// A member's name, "You" or "Mirai".
    pub from: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    /// Unix seconds.
    pub at: u64,
    pub kind: PostKind,
    /// The post this one answers; replies hang under it in the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<u64>,
    /// Files the member's turn changed (turn-end posts only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<FileStat>,
}

impl RoomPost {
    /// A post with no mentions, reply or changes; the room gives it its id when pushed.
    pub fn new(from: impl Into<String>, text: impl Into<String>, kind: PostKind, at: u64) -> Self {
        Self { id: 0, from: from.into(), text: text.into(), mentions: Vec::new(), at, kind, reply_to: None, changes: Vec::new() }
    }

    pub fn mentions_name(&self, name: &str) -> bool {
        self.mentions.iter().any(|mentioned| mentioned.eq_ignore_ascii_case(name))
    }

    /// An event row (hand-off, review end, conflict) rather than someone talking.
    pub fn is_event(&self) -> bool {
        matches!(self.kind, PostKind::Handoff { .. } | PostKind::Approved { .. } | PostKind::Conflict { .. } | PostKind::Released { .. })
    }
}

/// Length of a turn-end reply posted to the room; the rest stays in the member's thread.
pub const TURN_POST_CHARS: usize = 300;

/// The start of a long reply for the room: up to `max` chars, cut at the last sentence end (else the last space).
/// The bool says whether anything was cut off.
pub fn short_post(text: &str, max: usize) -> (String, bool) {
    let text = text.trim();
    if text.chars().count() <= max {
        return (text.to_string(), false);
    }
    let head: String = text.chars().take(max).collect();
    let sentence_end = head.char_indices().filter(|(_, ch)| matches!(ch, '.' | '!' | '?' | '\n')).map(|(at, ch)| at + ch.len_utf8()).last();
    let cut = sentence_end.filter(|at| *at > max / 3).or_else(|| head.rfind(' ')).unwrap_or(head.len());
    (head[..cut].trim_end().to_string(), true)
}

pub(crate) fn push_capped(room: &mut Vec<RoomPost>, post: RoomPost) {
    room.push(post);
    if room.len() > MAX_ROOM_POSTS {
        let extra = room.len() - MAX_ROOM_POSTS;
        room.drain(..extra);
    }
}
