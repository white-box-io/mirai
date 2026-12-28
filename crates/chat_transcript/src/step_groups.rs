//! Each reply's working steps (thoughts, tool calls, in-between notes) fold into one row, like Claude's and
//! Antigravity's apps: the answer stays in view, the steps open on a click.

use agent::thread::ChatItem;

#[derive(Debug, PartialEq)]
pub enum Block {
    /// One item shown as it is (your message, the answer, an error).
    Item(usize),
    /// The steps of one reply. `key` is stable per reply, for remembering open/closed.
    Steps { key: usize, items: Vec<usize>, tool_count: usize },
    /// Notes in a row ("moved to …", "model → …") drawn as one quiet line.
    Notes(Vec<usize>),
}

fn is_step(item: &ChatItem) -> bool {
    matches!(item, ChatItem::Thought(_) | ChatItem::Tool { .. } | ChatItem::Note(_) | ChatItem::Agent(_))
}

/// Splits a conversation into blocks. Within a reply, everything before its last agent message is a step;
/// a reply still running has no answer yet, so all of it is steps. Errors always stay visible.
#[cfg(test)]
pub fn blocks(items: &[ChatItem], last_reply_running: bool) -> Vec<Block> {
    blocks_from(items, 0, last_reply_running)
}

/// Blocks for `items[start..]`; `start` is 0 or a user message, so earlier blocks stay as they were.
pub fn blocks_from(items: &[ChatItem], start: usize, last_reply_running: bool) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut index = start;
    while index < items.len() {
        if matches!(items[index], ChatItem::User(_)) || index == start {
            let reply_start = if matches!(items[index], ChatItem::User(_)) {
                blocks.push(Block::Item(index));
                index + 1
            } else {
                index
            };
            let reply_end = items[reply_start..].iter().position(|item| matches!(item, ChatItem::User(_))).map(|offset| reply_start + offset).unwrap_or(items.len());
            let is_last_reply = reply_end == items.len();
            blocks.extend(reply_blocks(items, reply_start..reply_end, is_last_reply && last_reply_running));
            index = reply_end;
        } else {
            index += 1;
        }
    }
    blocks
}

fn reply_blocks(items: &[ChatItem], range: std::ops::Range<usize>, running: bool) -> Vec<Block> {
    let answer = if running { None } else { range.clone().rev().find(|&index| matches!(items[index], ChatItem::Agent(_))) };
    let step_end = answer.unwrap_or(range.end);
    let mut steps: Vec<usize> = range.clone().filter(|&index| index < step_end && is_step(&items[index])).collect();
    if steps.iter().all(|&index| matches!(items[index], ChatItem::Note(_))) {
        steps.clear();
    }
    let mut blocks = Vec::new();
    match steps.len() {
        0 => {}
        // A lone tool line is short enough to show; lone thinking still folds away.
        1 if !running && !matches!(items[steps[0]], ChatItem::Thought(_)) => blocks.push(Block::Item(steps[0])),
        _ => {
            let tool_count = steps.iter().filter(|&&index| matches!(items[index], ChatItem::Tool { .. })).count();
            blocks.push(Block::Steps { key: range.start, items: steps.clone(), tool_count });
        }
    }
    for index in range {
        let shown_alone = steps.binary_search(&index).is_err();
        if !shown_alone {
            continue;
        }
        let is_note = matches!(items[index], ChatItem::Note(_));
        match blocks.last_mut() {
            Some(Block::Notes(notes)) if is_note && notes.last() == Some(&(index - 1)) => notes.push(index),
            _ if is_note => blocks.push(Block::Notes(vec![index])),
            _ => blocks.push(Block::Item(index)),
        }
    }
    blocks
}

/// One line for a closed group: the step count, and while running the latest step.
pub fn summary(items: &[ChatItem], steps: &[usize], tool_count: usize, running: bool) -> String {
    // Indices can be stale for one frame when the chat was just replaced (compact), so never index directly.
    let steps: Vec<&ChatItem> = steps.iter().filter_map(|&index| items.get(index)).collect();
    let only_thinking = steps.iter().all(|item| matches!(item, ChatItem::Thought(_)));
    if only_thinking {
        return if running { "Thinking".to_string() } else { "Thought".to_string() };
    }
    let step_count = steps.iter().filter(|item| !matches!(item, ChatItem::Note(_))).count();
    let counts = if tool_count > 0 { format!("{step_count} steps · {tool_count} tools") } else { format!("{step_count} steps") };
    if !running {
        return format!("Worked · {counts}");
    }
    let latest = steps.iter().rev().find_map(|item| match item {
        ChatItem::Tool { title, .. } => Some(title.clone()),
        ChatItem::Thought(text) | ChatItem::Agent(text) | ChatItem::Note(text) => text.lines().find(|line| !line.trim().is_empty()).map(str::to_string),
        _ => None,
    });
    // The newest step, said short: a file's name, not its whole path.
    match latest.map(|latest| short_latest(&latest)) {
        Some(latest) if !latest.is_empty() => format!("Working · {latest}"),
        _ => format!("Working · {counts}"),
    }
}

fn short_latest(title: &str) -> String {
    let title = title.trim();
    if let Some((tool, _)) = ui::chat::mcp_tool_name(title) {
        return tool;
    }
    let cleaned = ui::chat::clean_command(title);
    match cleaned.split_once(' ') {
        Some((verb, rest)) if !rest.contains(' ') && (rest.contains('/') || rest.contains('\\')) => {
            format!("{verb} {}", rest.rsplit(['/', '\\']).next().unwrap_or(rest))
        }
        None if cleaned.contains('/') || cleaned.contains('\\') => cleaned.rsplit(['/', '\\']).next().unwrap_or(&cleaned).to_string(),
        _ => cleaned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(title: &str) -> ChatItem {
        ChatItem::Tool { id: title.into(), title: title.into(), kind: "read".into(), status: "completed".into(), details: Default::default() }
    }

    #[::core::prelude::v1::test]
    fn finished_reply_folds_steps_and_keeps_the_answer() {
        let items = vec![ChatItem::User("verify".into()), ChatItem::Thought("plan".into()), tool("check"), ChatItem::Agent("Let me also".into()), tool("grep"), ChatItem::Agent("All good".into())];
        let blocks = blocks(&items, false);
        assert_eq!(blocks, vec![Block::Item(0), Block::Steps { key: 1, items: vec![1, 2, 3, 4], tool_count: 2 }, Block::Item(5)]);
    }

    #[::core::prelude::v1::test]
    fn running_reply_folds_everything_so_far() {
        let items = vec![ChatItem::User("go".into()), tool("read"), ChatItem::Agent("partial".into())];
        assert_eq!(blocks(&items, true), vec![Block::Item(0), Block::Steps { key: 1, items: vec![1, 2], tool_count: 1 }]);
        assert_eq!(summary(&items, &[1, 2], 1, true), "Working · partial");
    }

    #[::core::prelude::v1::test]
    fn errors_stay_visible_and_one_step_is_not_folded() {
        let items = vec![ChatItem::User("go".into()), tool("read"), ChatItem::Agent("done".into()), ChatItem::Error("limit".into())];
        assert_eq!(blocks(&items, false), vec![Block::Item(0), Block::Item(1), Block::Item(2), Block::Item(3)]);
    }

    #[::core::prelude::v1::test]
    fn notes_in_a_row_become_one_block() {
        let items = vec![ChatItem::User("hi".into()), ChatItem::Agent("hey".into()), ChatItem::Note("moved".into()), ChatItem::Note("model".into())];
        assert_eq!(blocks(&items, false), vec![Block::Item(0), Block::Item(1), Block::Notes(vec![2, 3])]);
    }

    #[::core::prelude::v1::test]
    fn lone_thinking_folds_into_a_thought_line() {
        let items = vec![ChatItem::User("go".into()), ChatItem::Thought("plan it".into()), ChatItem::Agent("done".into())];
        assert_eq!(blocks(&items, false), vec![Block::Item(0), Block::Steps { key: 1, items: vec![1], tool_count: 0 }, Block::Item(2)]);
        assert_eq!(summary(&items, &[1], 0, false), "Thought");
    }
}
