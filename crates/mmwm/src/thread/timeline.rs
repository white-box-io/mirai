//! The thread's timeline as a virtual list: one row per chat item, plus a last row for the question that
//! waits on you or the working line. Only rows on screen are built, so long threads stay cheap.

use agent::thread::Thread;
use gpui_kit::*;
use hub::Hub;

pub struct Timeline {
    pub state: ListState,
    thread_id: Option<String>,
    /// Rows the list holds now.
    count: usize,
}

/// Every item, and the trailing row.
fn row_count(thread: &Thread) -> usize {
    thread.items.len() + 1
}

impl Timeline {
    pub fn new() -> Self {
        let state = ListState::new(0, ListAlignment::Top, px(800.));
        state.set_follow_mode(FollowMode::Tail);
        Self { state, thread_id: None, count: 0 }
    }

    /// Shows another thread (or none); the list starts over at its end.
    pub fn show(&mut self, thread_id: Option<&str>) {
        if self.thread_id.as_deref() == thread_id {
            return;
        }
        self.thread_id = thread_id.map(String::from);
        self.count = 0;
        self.state.reset(0);
        self.state.set_follow_mode(FollowMode::Tail);
    }

    /// Brings the rows in line with the hub: new items are added, the last ones measured again as they grow.
    pub fn sync(&mut self, hub: &Hub) {
        let count = self.thread_id.as_deref().and_then(|thread_id| hub.thread(thread_id)).map(row_count).unwrap_or(0);
        if count < self.count || (self.count == 0 && count > 0) {
            self.state.reset(count);
            self.state.set_follow_mode(FollowMode::Tail);
        } else if count > self.count {
            let old = self.count;
            self.state.splice(old - 1..old, count - old + 1);
        }
        self.count = count;
        if count > 0 {
            self.state.remeasure_items(count.saturating_sub(2)..count);
        }
    }

    pub fn is_following(&self) -> bool {
        self.state.is_following_tail()
    }

    pub fn follow_latest(&mut self) {
        self.state.set_follow_mode(FollowMode::Tail);
        self.state.scroll_to_end();
    }
}
