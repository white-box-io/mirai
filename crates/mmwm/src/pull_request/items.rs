//! What the pull request page holds: the feedback, which of it is ticked and which one shows on the right.

use std::collections::HashSet;

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use hub::pr_status::{self, ReviewComment};

use crate::MmwmWindow;

pub struct Feedback {
    pub number: u64,
    pub url: String,
    /// (check, its log).
    pub failed: Vec<(String, String)>,
    pub comments: Vec<ReviewComment>,
    pub passed: Vec<String>,
    pub pending: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FeedbackItem {
    Check(usize),
    Comment(usize),
}

impl Feedback {
    pub fn items(&self) -> Vec<FeedbackItem> {
        (0..self.failed.len()).map(FeedbackItem::Check).chain((0..self.comments.len()).map(FeedbackItem::Comment)).collect()
    }
}

/// The message with the ticked items in it, your word first. None when nothing is ticked.
pub fn fix_message(feedback: &Feedback, picked: &HashSet<FeedbackItem>, word: &str) -> Option<String> {
    let failed: Vec<(String, String)> = feedback.failed.iter().enumerate().filter(|(index, _)| picked.contains(&FeedbackItem::Check(*index))).map(|(_, check)| check.clone()).collect();
    let comments: Vec<ReviewComment> = feedback.comments.iter().enumerate().filter(|(index, _)| picked.contains(&FeedbackItem::Comment(*index))).map(|(_, comment)| comment.clone()).collect();
    if failed.is_empty() && comments.is_empty() {
        return None;
    }
    let prompt = pr_status::fix_prompt(&failed, &comments);
    Some(if word.is_empty() { prompt } else { format!("{word}\n\n{prompt}") })
}

pub struct PullRequestState {
    pub word: Entity<InputState>,
    pub feedback: Option<Feedback>,
    pub problem: Option<String>,
    pub loading: bool,
    pub picked: HashSet<FeedbackItem>,
    pub shown: Option<FeedbackItem>,
    /// Goes up with each read, so a late answer for another thread is dropped.
    reads: u32,
}

impl PullRequestState {
    pub fn new(window: &mut Window, cx: &mut Context<MmwmWindow>) -> Self {
        Self {
            word: cx.new(|cx| InputState::new(window, cx).placeholder("Add a word for the agent")),
            feedback: None,
            problem: None,
            loading: false,
            picked: HashSet::new(),
            shown: None,
            reads: 0,
        }
    }

    pub fn reset(&mut self) {
        self.feedback = None;
        self.problem = None;
        self.loading = false;
        self.picked.clear();
        self.shown = None;
        self.reads += 1;
    }

    pub fn start_loading(&mut self) -> u32 {
        self.loading = true;
        self.problem = None;
        self.reads += 1;
        self.reads
    }

    /// Everything is ticked the first time; a later read keeps nothing of the old ticks, as the items moved.
    pub fn finish_loading(&mut self, wanted: u32, read: Result<Feedback, String>) -> bool {
        if wanted != self.reads {
            return false;
        }
        self.loading = false;
        match read {
            Ok(feedback) => {
                self.picked = feedback.items().into_iter().collect();
                self.shown = feedback.items().first().copied();
                self.feedback = Some(feedback);
            }
            Err(problem) => self.problem = Some(problem),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn only_ticked_items_are_sent() {
        let comment = ReviewComment { path: "a.rs".into(), line: Some(4), body: "rename it".into(), author: "x".into(), outdated: false };
        let feedback = Feedback { number: 1, url: String::new(), failed: vec![("build".into(), "log".into())], comments: vec![comment], passed: Vec::new(), pending: 0 };
        assert_eq!(fix_message(&feedback, &HashSet::new(), "please"), None);
        let message = fix_message(&feedback, &HashSet::from([FeedbackItem::Comment(0)]), "please").unwrap();
        assert!(message.starts_with("please\n\n") && message.contains("rename it") && !message.contains("Check: build"));
    }
}
