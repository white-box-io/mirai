//! The live inbox: a message typed or posted while a turn runs reaches the agent at its next tool step.
//! It still waits in `follow_ups` (so the queued bar shows it); once delivered it leaves them. Anything the
//! agent never picked up before the turn ended is sent as a follow-up, as before.

use agent::thread::{LiveItem, Thread};
use serde_json::Value;

use crate::Hub;

const TEAM_HEADER: &str = "[Team room, new while you worked]";
const USER_HEADER: &str = "[New message from the user while you worked]";
const FOOTER: &str = "Read them now and adjust your work.";

fn lines_under(header: &str, items: &[&LiveItem]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let lines: Vec<String> = items.iter().map(|item| format!("- {}", item.text)).collect();
    Some(format!("{header}\n{}", lines.join("\n")))
}

/// The text an agent sees: team posts under one header, user messages under another.
pub(crate) fn render_block(items: &[LiveItem]) -> String {
    let team_items: Vec<&LiveItem> = items.iter().filter(|item| item.from_team).collect();
    let user_items: Vec<&LiveItem> = items.iter().filter(|item| !item.from_team).collect();
    let parts: Vec<String> = [lines_under(TEAM_HEADER, &team_items), lines_under(USER_HEADER, &user_items)].into_iter().flatten().collect();
    format!("{}\n{FOOTER}", parts.join("\n\n"))
}

fn write_inbox_file(session_id: &str, items: &[LiveItem]) {
    let path = paths::inbox_file(session_id);
    if items.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let bytes = serde_json::to_vec(&[render_block(items)]).unwrap_or_default();
    let _ = paths::safe_file::atomic_write(&path, &bytes);
}

/// Items whose inbox file is gone were picked up: they leave the inbox and the follow-ups. True when there were any.
pub(crate) fn drop_delivered(thread: &mut Thread) -> bool {
    let Some(session_id) = thread.session_id.as_deref() else { return false };
    if !thread.live_inbox.iter().any(|item| item.in_file) || paths::inbox_file(session_id).exists() {
        return false;
    }
    let (delivered, waiting): (Vec<LiveItem>, Vec<LiveItem>) = std::mem::take(&mut thread.live_inbox).into_iter().partition(|item| item.in_file);
    thread.live_inbox = waiting;
    remove_delivered_from_follow_ups(&mut thread.follow_ups, &delivered);
    true
}

/// Writes the inbox file with every message that is not being handed to the agent another way.
pub(crate) fn offer_inbox(thread: &mut Thread) {
    drop_delivered(thread);
    let Some(session_id) = thread.session_id.clone() else { return };
    for item in &mut thread.live_inbox {
        item.in_file = !item.is_sending();
    }
    let offered: Vec<LiveItem> = thread.live_inbox.iter().filter(|item| item.in_file).cloned().collect();
    write_inbox_file(&session_id, &offered);
}

impl Hub {
    /// A team room message: sent now to an idle thread, else queued for a busy one.
    pub(crate) fn send_team_message(&mut self, thread_id: String, text: String) -> Value {
        match self.thread_index_of(&thread_id) {
            Some(thread_index) if self.threads[thread_index].is_busy() => self.queue_follow_up(thread_index, text, true),
            _ => self.send_internal_message(thread_id, text),
        }
    }

    /// The agent asked for its inbox over MCP: everything waiting, as one block. None when empty.
    pub(crate) fn take_inbox(&mut self, thread_id: &str) -> Option<String> {
        let thread_index = self.thread_index_of(thread_id)?;
        let thread = &mut self.threads[thread_index];
        let (sending, items): (Vec<LiveItem>, Vec<LiveItem>) = std::mem::take(&mut thread.live_inbox).into_iter().partition(LiveItem::is_sending);
        thread.live_inbox = sending;
        if items.is_empty() {
            return None;
        }
        offer_inbox(thread);
        remove_delivered_from_follow_ups(&mut thread.follow_ups, &items);
        self.save();
        Some(render_block(&items))
    }

    /// You took a queued message back out of the bar: it must not reach the agent either.
    pub(crate) fn forget_live_item(&mut self, thread_index: usize, text: &str) {
        let thread = &mut self.threads[thread_index];
        let Some(at) = thread.live_inbox.iter().position(|item| item.text == text && !item.is_sending()) else { return };
        thread.live_inbox.remove(at);
        offer_inbox(thread);
    }

    /// Every half second: an inbox file that is gone means the hook delivered it.
    pub(crate) fn sync_live_inboxes(&mut self) {
        let mut any_delivered = false;
        for thread in &mut self.threads {
            any_delivered |= drop_delivered(thread);
        }
        if any_delivered {
            self.save();
        }
    }

    /// When the turn ended, what was not delivered stays in `follow_ups` to be sent next, and the file is deleted.
    /// A message in flight stays until the agent has answered.
    pub(crate) fn settle_live_inbox(&mut self, thread_index: usize, turn_ended: bool) {
        let thread = &mut self.threads[thread_index];
        if thread.live_inbox.is_empty() {
            return;
        }
        let delivered = drop_delivered(thread);
        if turn_ended {
            thread.live_inbox.retain(LiveItem::is_sending);
            offer_inbox(thread);
        }
        if delivered || turn_ended {
            self.save();
        }
    }
}

fn remove_delivered_from_follow_ups(follow_ups: &mut Vec<String>, items: &[LiveItem]) {
    for item in items {
        if let Some(at) = follow_ups.iter().position(|waiting| *waiting == item.text) {
            follow_ups.remove(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str, from_team: bool) -> LiveItem {
        LiveItem::new(text, from_team)
    }

    #[test]
    fn block_groups_team_posts_and_user_messages_under_their_headers() {
        let block = render_block(&[item("API: done", true), item("also fix the title", false)]);
        assert!(block.starts_with("[Team room, new while you worked]\n- API: done"));
        assert!(block.contains("[New message from the user while you worked]\n- also fix the title"));
        assert!(block.ends_with("Read them now and adjust your work."));
    }

    #[test]
    fn delivered_items_leave_the_follow_ups_once_each() {
        let mut follow_ups = vec!["a".to_string(), "b".to_string(), "a".to_string()];
        remove_delivered_from_follow_ups(&mut follow_ups, &[item("a", false)]);
        assert_eq!(follow_ups, ["b", "a"]);
    }
}
