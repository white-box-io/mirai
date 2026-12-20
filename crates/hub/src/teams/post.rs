//! Posting in the room, waking the members a post mentions, the turn-end post, and reading the room.

use agent::thread::{ChatItem, Review, Thread};
use serde_json::{Value, json};
use team::{FileStat, MIRAI, PostKind, TURN_POST_CHARS, YOU, short_post};

use super::{now, prompt};
use crate::Hub;
use crate::calls::error;

/// Room posts `team_read` returns at most.
const READ_LIMIT: usize = 40;

/// The agent's last reply of the turn that just ended: the last agent text after the last message it was sent.
fn last_reply(thread: &Thread) -> Option<String> {
    let since_prompt = thread.items.iter().rposition(|item| matches!(item, ChatItem::User(_))).map(|at| at + 1).unwrap_or(0);
    thread.items[since_prompt..].iter().rev().find_map(|item| match item {
        ChatItem::Agent(text) if !text.trim().is_empty() => Some(text.clone()),
        _ => None,
    })
}

impl Hub {
    /// `caller_thread` None = you (then `team_id` names the team).
    pub(crate) fn team_post(&mut self, team_id: Option<String>, caller_thread: Option<String>, text: String, reply_to: Option<u64>) -> Value {
        let Some(team_index) = self.team_index_for(team_id.as_deref(), caller_thread.as_deref()) else {
            return error("not in a team: team_post works only from a team's leader or helper thread");
        };
        if text.trim().is_empty() {
            return error("text is required");
        }
        let from = match caller_thread.as_deref() {
            None => YOU.to_string(),
            Some(thread_id) => match self.teams[team_index].member_by_thread(thread_id).filter(|member| !member.removed) {
                Some(member) => member.name.clone(),
                None => return error("this thread is not a member of that team"),
            },
        };
        let post_id = self.teams[team_index].post_reply(&from, &text, reply_to, now());
        if from == YOU {
            self.teams[team_index].you_posted();
        }
        if from == YOU && self.teams[team_index].waiting_for_first_message {
            self.team_begin_with_first_message(team_index, &text);
        } else {
            self.route_post(team_index, post_id, false);
        }
        self.save_team(team_index);
        let mentions = self.teams[team_index].room.iter().find(|post| post.id == post_id).map(|post| post.mentions.clone()).unwrap_or_default();
        json!({ "teamId": self.teams[team_index].id, "postId": post_id, "mentions": mentions })
    }

    /// Wakes the members a post mentions. A post of yours with no mention goes to the leader; a helper's turn-end
    /// post with no mention also goes to the leader when `wake_leader` is set. Agent wakes count toward the pause.
    pub(super) fn route_post(&mut self, team_index: usize, post_id: u64, wake_leader: bool) {
        let team = &self.teams[team_index];
        let Some(post) = team.room.iter().find(|post| post.id == post_id).cloned() else { return };
        let from_you = post.from == YOU;
        let mut targets: Vec<String> = post
            .mentions
            .iter()
            .filter(|name| !name.eq_ignore_ascii_case(YOU) && !name.eq_ignore_ascii_case(&post.from))
            .filter_map(|name| team.member_by_name(name).map(|member| member.thread_id.clone()))
            .collect();
        let leader_thread = team.leader_thread_id.clone();
        let unaddressed = targets.is_empty() && !post.mentions_name(YOU);
        if unaddressed && (from_you || wake_leader) && team.leader().is_some_and(|leader| leader.name != post.from) {
            targets.push(leader_thread);
        }
        let message = prompt::wake_message(&post, team);
        for target in targets {
            if !from_you && !self.allow_team_wake(team_index) {
                break;
            }
            self.send_team_message(target, message.clone());
        }
    }

    /// Counts an agent-to-agent wake; posts the pause note the first time the guard stops one.
    fn allow_team_wake(&mut self, team_index: usize) -> bool {
        let team = &mut self.teams[team_index];
        let was_paused = team.paused;
        if team.allow_agent_wake() {
            return true;
        }
        if !was_paused {
            team.note("Paused: the agents woke each other many times without you. Write in the room to go on.", now());
            agent::sounds::play(agent::sounds::Sound::ApprovalNeeded);
        }
        false
    }

    /// A member's turn ended: the start of its reply goes to the room, and the members it mentions wake.
    pub(crate) fn team_after_turn(&mut self, thread_index: usize, ok: bool) {
        let thread = &self.threads[thread_index];
        let Some(team_index) = self.team_index_of_thread(&thread.id) else { return };
        let Some(member) = self.teams[team_index].member_by_thread(&thread.id).cloned() else { return };
        self.release_team_claims(team_index, &member.name);
        let thread = &self.threads[thread_index];
        let Some(reply) = last_reply(thread).filter(|_| ok) else {
            if !ok {
                self.teams[team_index].note(&format!("{}'s turn failed; see its thread.", member.name), now());
                self.save_team(team_index);
            }
            return;
        };
        let review_wakes_leader = thread.review == Review::Waiting;
        let changes: Vec<FileStat> = thread.turn_changes().into_iter().map(|(path, added, removed)| FileStat { path, added, removed }).collect();
        let (head, cut) = short_post(&reply, TURN_POST_CHARS);
        let text = if cut { format!("{head} … more in its thread") } else { head };
        let mentions = self.teams[team_index].expand_mentions(&reply, &member.name);
        let post_id = self.teams[team_index].post(&member.name, &text, now());
        if let Some(post) = self.teams[team_index].post_mut(post_id) {
            post.mentions = mentions;
            post.changes = changes;
        }
        self.route_post(team_index, post_id, !member.leader && !review_wakes_leader);
        self.save_team(team_index);
    }

    /// Room posts after `since` (newest `READ_LIMIT`) and the members, for an agent.
    pub(crate) fn team_read(&self, team_id: Option<String>, caller_thread: Option<String>, since: u64) -> Value {
        let Some(team_index) = self.team_index_for(team_id.as_deref(), caller_thread.as_deref()) else {
            return error("not in a team: team_read works only from a team's leader or helper thread");
        };
        let team = &self.teams[team_index];
        let posts: Vec<&team::RoomPost> = team.posts_after(since).collect();
        let skipped = posts.len().saturating_sub(READ_LIMIT);
        let lines: Vec<String> = posts[skipped..].iter().map(|post| post_line(post)).collect();
        let members: Vec<Value> = team
            .active_members()
            .map(|member| {
                let busy = self.thread(&member.thread_id).is_some_and(|thread| thread.is_busy());
                json!({ "name": member.name, "role": member.role, "agent": member.agent_id, "state": if busy { "working" } else { "idle" } })
            })
            .collect();
        json!({ "teamId": team.id, "task": team.task, "members": members, "posts": lines, "olderSkipped": skipped, "paused": team.paused, "lastPostId": team.next_post_id.saturating_sub(1) })
    }
}

fn post_line(post: &team::RoomPost) -> String {
    let reply = post.reply_to.map(|id| format!(" (reply to #{id})")).unwrap_or_default();
    match &post.kind {
        PostKind::AddRequest { name, role, status, .. } => format!("#{} {}: asks to add {name} ({role}) [{status:?}]", post.id, post.from),
        PostKind::Note => format!("#{} {MIRAI}: {}", post.id, post.text),
        PostKind::Handoff { task, from, to, reason, .. } => format!("#{} {}: moved \"{task}\" from {from} to {to} ({reason})", post.id, post.from),
        PostKind::Review { file, findings, round } => format!("#{} {}: review of {file}, round {round}: {}", post.id, post.from, team::finding_counts(findings)),
        PostKind::Approved { file, round, .. } => format!("#{} {}: approved {file} (round {round})", post.id, post.from),
        PostKind::Conflict { file, holder, waiting } => format!("#{} {MIRAI}: {holder} and {waiting} both edit {file}; {waiting} paused on it", post.id),
        PostKind::Released { file, holder, waiting } => format!("#{} {MIRAI}: {holder} released {file}; {waiting} may go on", post.id),
        _ => format!("#{}{reply} {}: {}", post.id, post.from, post.text),
    }
}
