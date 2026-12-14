//! The hub's side of reviews: a worker read by the thread that started it counts as reviewed.

use agent::thread::{ChatItem, Review, ThreadState};

use crate::Hub;

impl Hub {
    /// The thread that started a worker read its result or diff: mark the worker reviewed.
    pub(crate) fn mark_reviewed(&mut self, thread_id: &str) {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return };
        let thread = &mut self.threads[thread_index];
        if thread.review != Review::Waiting || thread.state == ThreadState::Running {
            return;
        }
        thread.review = Review::Approved;
        thread.items.push(ChatItem::Note("reviewed".into()));
        self.save();
    }
}
