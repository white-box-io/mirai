//! One line of the team room: a message, a join, a note from Mirai, or a request to add a member.

use serde::{Deserialize, Serialize};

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
}

impl RoomPost {
    pub fn mentions_name(&self, name: &str) -> bool {
        self.mentions.iter().any(|mentioned| mentioned.eq_ignore_ascii_case(name))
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
