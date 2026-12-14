//! A chat's blocks, kept current as it grows: only the last reply is grouped again, so a chat of
//! 100,000 messages costs the same per update as a chat of ten.

use std::ops::Range;

use agent::thread::ChatItem;

use crate::step_groups::{self, Block};

/// What changed since the last update, in block positions.
#[derive(Debug, PartialEq)]
pub enum RowsChange {
    None,
    /// Another chat, or the chat got shorter: everything is new.
    Reset,
    /// `old_range` was replaced by `new_count` blocks.
    Splice { old_range: Range<usize>, new_count: usize },
    /// Same blocks; the last item's text grew.
    LastGrew,
}

#[derive(Default)]
pub struct ChatRows {
    thread_id: Option<String>,
    blocks: Vec<Block>,
    item_count: usize,
    running: bool,
    last_item_length: usize,
    /// Where the last reply begins: its user message, or 0.
    last_reply_start: usize,
    /// Blocks before the last reply; they never change again.
    settled_blocks: usize,
    /// Text length of every item but the last.
    settled_characters: usize,
}

impl ChatRows {
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The block belongs to the newest reply (the only one that can still be running).
    pub fn is_in_last_reply(&self, block: usize) -> bool {
        block >= self.settled_blocks
    }

    pub fn update(&mut self, thread_id: &str, items: &[ChatItem], running: bool) -> RowsChange {
        let same_chat = self.thread_id.as_deref() == Some(thread_id) && items.len() >= self.item_count;
        if !same_chat {
            self.rebuild(thread_id, items, running);
            return RowsChange::Reset;
        }
        let last_item_length = items.last().map(item_length).unwrap_or(0);
        if items.len() == self.item_count && running == self.running {
            if last_item_length == self.last_item_length {
                return RowsChange::None;
            }
            self.last_item_length = last_item_length;
            return RowsChange::LastGrew;
        }
        let old_range = self.settled_blocks..self.blocks.len();
        let newly_settled = self.item_count.saturating_sub(1)..items.len().saturating_sub(1);
        self.settled_characters += items[newly_settled].iter().map(item_length).sum::<usize>();
        self.regroup_last_reply(items, running);
        RowsChange::Splice { new_count: self.blocks.len() - old_range.start, old_range }
    }

    fn rebuild(&mut self, thread_id: &str, items: &[ChatItem], running: bool) {
        *self = ChatRows { thread_id: Some(thread_id.to_string()), ..ChatRows::default() };
        self.settled_characters = items[..items.len().saturating_sub(1)].iter().map(item_length).sum();
        self.regroup_last_reply(items, running);
    }

    /// Groups the last reply again from where it began; finds where the newest reply now begins.
    fn regroup_last_reply(&mut self, items: &[ChatItem], running: bool) {
        let from = self.last_reply_start;
        self.blocks.truncate(self.settled_blocks);
        self.blocks.extend(step_groups::blocks_from(items, from, running));
        let newest_user = (from..items.len()).rev().find(|&index| matches!(items[index], ChatItem::User(_)));
        if let Some(newest_user) = newest_user {
            self.last_reply_start = newest_user;
            self.settled_blocks = self.blocks.iter().rposition(|block| *block == Block::Item(newest_user)).unwrap_or(self.settled_blocks);
        }
        self.item_count = items.len();
        self.running = running;
        self.last_item_length = items.last().map(item_length).unwrap_or(0);
    }

    #[cfg(test)]
    pub fn characters(&self, items: &[ChatItem]) -> usize {
        self.settled_characters + items.last().map(item_length).unwrap_or(0)
    }
}

pub fn item_length(item: &ChatItem) -> usize {
    match item {
        ChatItem::User(text) | ChatItem::Agent(text) => text.len(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(title: &str) -> ChatItem {
        ChatItem::Tool { id: title.into(), title: title.into(), kind: "read".into(), status: "completed".into(), details: Default::default() }
    }

    fn conversation(turns: usize) -> Vec<ChatItem> {
        (0..turns).flat_map(|turn| [ChatItem::User(format!("ask {turn}")), ChatItem::Thought("plan".into()), tool("grep"), tool("read"), ChatItem::Agent(format!("answer {turn}"))]).collect()
    }

    /// Growing a chat item by item, running and not, always gives the same blocks as grouping it whole.
    #[::core::prelude::v1::test]
    fn growing_matches_a_full_regroup() {
        let all = conversation(6);
        let mut rows = ChatRows::default();
        for count in 0..=all.len() {
            for running in [true, false] {
                rows.update("chat", &all[..count], running);
                assert_eq!(rows.blocks(), step_groups::blocks(&all[..count], running).as_slice(), "count {count}, running {running}");
                let characters: usize = all[..count].iter().map(item_length).sum();
                assert_eq!(rows.characters(&all[..count]), characters);
            }
        }
    }

    #[::core::prelude::v1::test]
    fn a_new_turn_splices_only_the_tail() {
        let all = conversation(1000);
        let mut rows = ChatRows::default();
        assert_eq!(rows.update("chat", &all[..all.len() - 5], false), RowsChange::Reset);
        let before = rows.blocks().len();
        let change = rows.update("chat", &all, false);
        assert_eq!(change, RowsChange::Splice { old_range: before - 3..before, new_count: 6 });
        assert_eq!(rows.update("chat", &all, false), RowsChange::None);
        assert_eq!(rows.update("other", &all, false), RowsChange::Reset);
    }

    #[::core::prelude::v1::test]
    fn streaming_text_is_last_grew() {
        let mut items = conversation(2);
        let mut rows = ChatRows::default();
        rows.update("chat", &items, false);
        if let Some(ChatItem::Agent(text)) = items.last_mut() {
            text.push_str(" more");
        }
        assert_eq!(rows.update("chat", &items, false), RowsChange::LastGrew);
        assert_eq!(rows.characters(&items), items.iter().map(item_length).sum::<usize>());
    }
}
