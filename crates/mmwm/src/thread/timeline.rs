//! The chat as a virtual list of blocks: your message, then each reply's working steps folded into one group, then
//! the answer. A last row holds the question that waits on you. Only rows on screen are built.

use agent::thread::{ChatItem, Thread, ThreadState};
use chat_transcript::step_groups::{Block, blocks_from};
use gpui_kit::*;
use hub::Hub;

pub struct Timeline {
    pub state: ListState,
    thread_id: Option<String>,
    /// The blocks the list shows now, before the trailing row.
    pub blocks: Vec<Block>,
    /// The items that are your messages, for the spine.
    pub prompts: std::collections::HashSet<usize>,
    /// Rows the list holds now (blocks + the trailing row).
    count: usize,
}

/// The thread runs a turn, or waits for its session to run one.
pub fn is_running(thread: &Thread) -> bool {
    thread.state == ThreadState::Running || thread.queued_prompt.is_some()
}

impl Timeline {
    pub fn new() -> Self {
        let state = ListState::new(0, ListAlignment::Top, px(800.));
        state.set_follow_mode(FollowMode::Tail);
        Self { state, thread_id: None, blocks: Vec::new(), prompts: Default::default(), count: 0 }
    }

    /// Shows another thread (or none); the list starts over at its end.
    pub fn show(&mut self, thread_id: Option<&str>) {
        if self.thread_id.as_deref() == thread_id {
            return;
        }
        self.thread_id = thread_id.map(String::from);
        self.blocks.clear();
        self.count = 0;
        self.state.reset(0);
        self.state.set_follow_mode(FollowMode::Tail);
    }

    /// Brings the rows in line with the hub: new blocks are added, the last ones measured again as they grow.
    pub fn sync(&mut self, hub: &Hub) {
        let thread = self.thread_id.as_deref().and_then(|thread_id| hub.thread(thread_id));
        self.blocks = thread.map(|thread| blocks_from(&thread.items, 0, is_running(thread))).unwrap_or_default();
        self.prompts = thread.map(|thread| (0..thread.items.len()).filter(|&index| matches!(thread.items[index], ChatItem::User(_))).collect()).unwrap_or_default();
        let count = if thread.is_some() { self.blocks.len() + 1 } else { 0 };
        if count < self.count || (self.count == 0 && count > 0) {
            self.state.reset(count);
            self.state.set_follow_mode(FollowMode::Tail);
        } else if count > self.count {
            let old = self.count;
            self.state.splice(old - 1..old, count - old + 1);
        }
        self.count = count;
        if count > 0 {
            self.state.remeasure_items(count.saturating_sub(3)..count);
        }
    }

    /// A row opened or closed: measure it again.
    pub fn remeasure(&mut self, row: usize) {
        if row < self.count {
            self.state.remeasure_items(row..row + 1);
        }
    }

    pub fn is_following(&self) -> bool {
        self.state.is_following_tail()
    }

    pub fn go_to_row(&mut self, row: usize) {
        self.state.scroll_to(ListOffset { item_ix: row, offset_in_item: px(0.) });
    }

    pub fn follow_latest(&mut self) {
        self.state.set_follow_mode(FollowMode::Tail);
        self.state.scroll_to_end();
    }
}
