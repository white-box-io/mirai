//! What one chat row shows, copied out of the hub so drawing never holds its lock.

use std::path::PathBuf;

use agent::thread::{ChatItem, Thread};
use chat_transcript::step_groups::Block;
use hub::Hub;

use super::steps::{GroupData, step_of};
use super::timeline::is_running;
use crate::data::needs_you::{NeedKind, asks_now};
use crate::data::projects::project_name;
use crate::data::{ages, thread_status};

pub struct PromptData {
    pub words: String,
    pub pictures: Vec<PathBuf>,
    pub time: Option<String>,
    /// It joined a turn that was already running.
    pub steered: bool,
    /// A hairline above parts this turn from the one before.
    pub starts_turn: bool,
}

/// The quiet line under an answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FootData {
    /// The turn's step group: its key and how many steps it has.
    pub steps: Option<(usize, usize)>,
    pub took: Option<String>,
    /// (files, added, removed) of the thread, on its last answer.
    pub changed: Option<(usize, usize, usize)>,
    /// The turn's message, when the files as they were then can be put back.
    pub restore_to: Option<usize>,
}

pub enum RowData {
    Prompt(PromptData),
    Answer { index: usize, text: String, foot: FootData },
    Steps(GroupData),
    Item { index: usize, item: ChatItem },
    Notes(Vec<String>),
    /// The last row: the question that waits on you, and for how long it has.
    End { asks: Option<NeedKind>, waiting_for: String },
    Gone,
}

/// "45s", "2m 14s", "1h 3m".
pub fn duration_label(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds / 60 % 60),
    }
}

fn is_answer(thread: &Thread, block: Option<&Block>) -> bool {
    matches!(block, Some(Block::Item(index)) if matches!(thread.items.get(*index), Some(ChatItem::Agent(_))))
}

fn prompt_data(thread: &Thread, index: usize, text: &str) -> PromptData {
    let (words, pictures) = crate::composer::split_references(text);
    let steered = thread.steered.contains(&index);
    PromptData { words, pictures, time: thread.sent_at.get(&index).map(|&sent| ages::short_clock(sent)), steered, starts_turn: index > 0 && !steered }
}

fn foot_data(thread: &Thread, blocks: &[Block], row: usize, index: usize) -> FootData {
    let steps = row.checked_sub(1).and_then(|before| blocks.get(before)).and_then(|block| match block {
        Block::Steps { key, items, .. } => Some((*key, items.iter().filter(|&&item| !matches!(thread.items.get(item), Some(ChatItem::Note(_)))).count())),
        _ => None,
    });
    let prompt = (0..index).rev().find(|item| matches!(thread.items.get(*item), Some(ChatItem::User(_))) && !thread.steered.contains(item));
    let is_last = !is_running(thread) && !(row + 1..blocks.len()).any(|later| is_answer(thread, blocks.get(later)));
    let added = thread.changes.iter().map(|change| change.added).sum();
    let removed = thread.changes.iter().map(|change| change.removed).sum();
    FootData {
        steps,
        took: thread.last_turn.filter(|_| is_last).map(|took| duration_label(took.as_secs())),
        changed: (is_last && !thread.changes.is_empty()).then_some((thread.changes.len(), added, removed)),
        restore_to: prompt.filter(|&prompt| agent::checkpoints::has(&thread.id, prompt)),
    }
}

fn group_data(thread: &Thread, blocks: &[Block], row: usize, key: usize, items: &[usize]) -> GroupData {
    let is_last = !blocks[row + 1..].iter().any(|block| matches!(block, Block::Steps { .. }));
    let running = is_running(thread) && is_last;
    let steps = items.iter().filter_map(|&index| thread.items.get(index).and_then(|item| step_of(item, index, &thread.changes))).collect();
    GroupData { key, steps, running, answered: !running && is_answer(thread, blocks.get(row + 1)) }
}

fn item_row(thread: &Thread, blocks: &[Block], row: usize, index: usize) -> RowData {
    match thread.items.get(index) {
        Some(ChatItem::User(text)) => RowData::Prompt(prompt_data(thread, index, text)),
        Some(ChatItem::Agent(text) | ChatItem::Cached { text, .. }) => RowData::Answer { index, text: text.clone(), foot: foot_data(thread, blocks, row, index) },
        Some(item) => RowData::Item { index, item: item.clone() },
        None => RowData::Gone,
    }
}

pub fn read_row(hub: &Hub, thread_id: &str, blocks: &[Block], row: usize) -> RowData {
    let Some(thread) = hub.thread(thread_id) else { return RowData::Gone };
    match blocks.get(row) {
        Some(Block::Item(index)) => item_row(thread, blocks, row, *index),
        Some(Block::Steps { key, items, .. }) => RowData::Steps(group_data(thread, blocks, row, *key, items)),
        Some(Block::Notes(indices)) => {
            let note = |&index: &usize| match thread.items.get(index) {
                Some(ChatItem::Note(text)) => Some(text.clone()),
                _ => None,
            };
            RowData::Notes(indices.iter().filter_map(note).collect())
        }
        None if row == blocks.len() => {
            RowData::End { asks: asks_now(thread, &project_name(hub, &thread.cwd)), waiting_for: ages::age_of(thread_status::last_active_unix(thread)) }
        }
        None => RowData::Gone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_transcript::step_groups::blocks_from;

    #[::core::prelude::v1::test]
    fn durations_are_short() {
        assert_eq!(duration_label(45), "45s");
        assert_eq!(duration_label(134), "2m 14s");
        assert_eq!(duration_label(3780), "1h 3m");
    }

    fn tool(id: &str) -> ChatItem {
        ChatItem::Tool { id: id.into(), title: "Read".into(), kind: "read".into(), status: "completed".into(), details: Default::default() }
    }

    #[::core::prelude::v1::test]
    fn an_answer_counts_the_steps_before_it() {
        let mut thread = Thread::new(0, String::new());
        thread.id = "mmwm-foot-test".into();
        thread.items = vec![ChatItem::User("go".into()), tool("a"), tool("b"), ChatItem::Agent("done".into())];
        let blocks = blocks_from(&thread.items, 0, false);
        assert_eq!(foot_data(&thread, &blocks, 2, 3).steps, Some((1, 2)));
        assert!(group_data(&thread, &blocks, 1, 1, &[1, 2]).answered);
    }
}
