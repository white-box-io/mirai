//! Where a thread stands, as mmwm shows it: needs you (amber), working (blue), failed, or idle with its age.

use agent::thread::plan_mode::PlanPhase;
use agent::thread::{Review, Thread, ThreadState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadStatus {
    /// A question (permission prompt), a review waiting, or a plan waiting for approval.
    NeedsYou,
    Working,
    Failed,
    Idle,
}

impl ThreadStatus {
    /// The word the Details tab and the hover card show.
    pub fn word(self) -> &'static str {
        match self {
            Self::NeedsYou => "needs you",
            Self::Working => "working",
            Self::Failed => "failed",
            Self::Idle => "idle",
        }
    }
}

pub fn status_of(thread: &Thread) -> ThreadStatus {
    if needs_you(thread) {
        ThreadStatus::NeedsYou
    } else if thread.state == ThreadState::Running || thread.session_opening || thread.queued_prompt.is_some() {
        ThreadStatus::Working
    } else if thread.state == ThreadState::Failed {
        ThreadStatus::Failed
    } else {
        ThreadStatus::Idle
    }
}

pub fn needs_you(thread: &Thread) -> bool {
    thread.pending_permission.is_some() || thread.review == Review::Waiting || plan_waits(thread)
}

/// Plan first: the roadmap is proposed and waits for your approval.
pub fn plan_waits(thread: &Thread) -> bool {
    thread.plan_mode.as_ref().is_some_and(|plan| plan.phase == PlanPhase::Proposed)
}

/// The second line of a sidebar row, like Claude Duet's task list: what the thread is doing in one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPhase {
    /// A question or a plan waits on you.
    Question,
    /// Finished work waits for your look.
    Review,
    Working,
    Failed,
    Done,
    /// No turn yet.
    New,
}

impl RowPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Question => "Needs you",
            Self::Review => "Ready for review",
            Self::Working => "Working",
            Self::Failed => "Failed",
            Self::Done => "Done",
            Self::New => "New",
        }
    }
}

pub fn row_phase(thread: &Thread) -> RowPhase {
    if thread.pending_permission.is_some() || plan_waits(thread) {
        return RowPhase::Question;
    }
    if thread.review == Review::Waiting {
        return RowPhase::Review;
    }
    match status_of(thread) {
        ThreadStatus::Working => RowPhase::Working,
        ThreadStatus::Failed => RowPhase::Failed,
        _ if thread.turns > 0 || !thread.items.is_empty() => RowPhase::Done,
        _ => RowPhase::New,
    }
}

/// The latest step in one line: the agent's last words, the last tool, an error or a note.
pub fn last_step(thread: &Thread) -> String {
    use agent::thread::ChatItem;
    let text = thread.items.iter().rev().find_map(|item| match item {
        ChatItem::Agent(text) | ChatItem::Error(text) | ChatItem::Note(text) | ChatItem::Plan(text) => Some(text.as_str()),
        ChatItem::Tool { title, .. } => Some(title.as_str()),
        ChatItem::Cached { text, .. } => Some(text.as_str()),
        ChatItem::User(text) => Some(text.as_str()),
        _ => None,
    });
    let line = text.and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty())).unwrap_or("No messages yet");
    line.trim_start_matches(['#', '*', '-', '>', ' ']).chars().take(120).collect()
}

/// Unix seconds of the thread's last activity.
pub fn last_active_unix(thread: &Thread) -> u64 {
    thread.last_active_at.duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}
