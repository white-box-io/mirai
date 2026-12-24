//! Where a thread stands, in one word: it asks you, waits for review, works, failed, is done or is new.

use agent::thread::plan_mode::PlanPhase;
use agent::thread::{ChatItem, Review, Thread, ThreadState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RowPhase {
    /// A question (permission prompt) or a plan waits on you.
    Question,
    /// Finished work waits for your look.
    Review,
    Working,
    Failed,
    Done,
    /// No turn yet.
    #[default]
    New,
}

impl RowPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Question => "Asks",
            Self::Review => "Review",
            Self::Working => "Working",
            Self::Failed => "Failed",
            Self::Done => "Done",
            Self::New => "New",
        }
    }

    /// The word shows in a row only when you can act on it; the ring says the rest.
    pub fn needs_a_word(self) -> bool {
        matches!(self, Self::Question | Self::Review | Self::Failed)
    }
}

/// Plan first: the roadmap is proposed and waits for your approval.
pub fn plan_waits(thread: &Thread) -> bool {
    thread.plan_mode.as_ref().is_some_and(|plan| plan.phase == PlanPhase::Proposed)
}

pub fn row_phase(thread: &Thread) -> RowPhase {
    if thread.pending_permission.is_some() || plan_waits(thread) {
        RowPhase::Question
    } else if thread.state == ThreadState::Running || thread.session_opening || thread.queued_prompt.is_some() {
        RowPhase::Working
    } else if thread.review == Review::Waiting {
        RowPhase::Review
    } else if thread.state == ThreadState::Failed {
        RowPhase::Failed
    } else if thread.turns > 0 || !thread.items.is_empty() {
        RowPhase::Done
    } else {
        RowPhase::New
    }
}

/// The latest step in one line: the agent's last words, the last tool, an error or a note.
pub fn last_step(thread: &Thread) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn thread() -> Thread {
        Thread::new(0, "C:\\work".into())
    }

    #[::core::prelude::v1::test]
    fn a_question_comes_before_everything_else() {
        let mut thread = thread();
        assert_eq!(row_phase(&thread), RowPhase::New);
        thread.turns = 1;
        assert_eq!(row_phase(&thread), RowPhase::Done);
        thread.review = Review::Waiting;
        assert_eq!(row_phase(&thread), RowPhase::Review);
        thread.state = ThreadState::Running;
        assert_eq!(row_phase(&thread), RowPhase::Working, "a new turn is running over the old work");
    }
}
