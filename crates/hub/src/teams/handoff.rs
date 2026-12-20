//! Hand off (leader only): a task moves from one member to another. The room shows one event row; the new owner is
//! sent the old owner's recent work and the files it changed, and the old owner is told to stop.

use agent::thread::{ChatItem, Thread};
use serde_json::{Value, json};
use team::{PostKind, RoomPost};

use super::{now, prompt};
use crate::Hub;
use crate::calls::error;

/// Last agent replies of the old owner passed on as history.
const HISTORY_REPLIES: usize = 4;
const HISTORY_CHARS: usize = 600;

/// The old owner's last few replies, newest last, each cut short.
fn recent_history(thread: &Thread) -> String {
    let replies: Vec<String> = thread
        .items
        .iter()
        .rev()
        .filter_map(|item| match item {
            ChatItem::Agent(text) if !text.trim().is_empty() => Some(team::short_post(text, HISTORY_CHARS).0),
            _ => None,
        })
        .take(HISTORY_REPLIES)
        .collect();
    if replies.is_empty() {
        return "(no replies yet)".into();
    }
    replies.into_iter().rev().map(|reply| format!("- {reply}")).collect::<Vec<_>>().join("\n")
}

impl Hub {
    pub(crate) fn team_handoff(&mut self, caller_thread: String, task: String, from: String, to: String, reason: String) -> Value {
        let Some(team_index) = self.team_index_of_thread(&caller_thread) else { return error("not in a team: team_handoff works only from a team's leader thread") };
        let team = &self.teams[team_index];
        if team.leader_thread_id != caller_thread {
            return error("only the leader hands off tasks");
        }
        let (Some(old_owner), Some(new_owner)) = (team.member_by_name(&from).cloned(), team.member_by_name(&to).cloned()) else {
            return error(format!("no member '{from}' or '{to}' in this team"));
        };
        if old_owner.name == new_owner.name {
            return error("from and to are the same member");
        }
        if task.trim().is_empty() {
            return error("task is required");
        }
        let leader = team.leader().map(|member| member.name.clone()).unwrap_or_else(|| "Leader".into());
        let (history, files) = match self.thread(&old_owner.thread_id) {
            Some(thread) => (recent_history(thread), thread.changes.iter().map(|change| change.path.clone()).collect::<Vec<_>>()),
            None => ("(thread gone)".to_string(), Vec::new()),
        };
        let reason = if reason.trim().is_empty() { "no reason given".to_string() } else { reason.trim().to_string() };
        let kind = PostKind::Handoff { task: task.trim().to_string(), from: old_owner.name.clone(), to: new_owner.name.clone(), reason: reason.clone(), files: files.len() };
        let text = format!("\"{}\" moved from {} to {}", task.trim(), old_owner.name, new_owner.name);
        let post_id = self.teams[team_index].push(RoomPost::new(leader, text, kind, now()));
        self.send_team_message(new_owner.thread_id.clone(), prompt::handoff_message(task.trim(), &old_owner.name, &reason, &history, &files));
        self.send_team_message(old_owner.thread_id.clone(), format!("The leader moved \"{}\" to {}. Stop working on it and go on with the rest of your part.", task.trim(), new_owner.name));
        self.save_team(team_index);
        json!({ "postId": post_id, "movedTo": new_owner.name, "filesPassed": files.len() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_the_last_replies_in_order() {
        let mut thread = Thread::new(0, String::new());
        for text in ["one", "two", "three", "four", "five"] {
            thread.items.push(ChatItem::Agent(text.into()));
        }
        assert_eq!(recent_history(&thread), "- two\n- three\n- four\n- five");
    }
}
