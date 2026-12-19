//! Adding members (straight away, or as a request you approve in the room) and taking them off the team.

use serde_json::{Value, json};
use team::{Growth, MemberSpec, PostKind, RequestStatus, RoomPost};

use super::{now, prompt};
use crate::Hub;
use crate::calls::error;

impl Hub {
    /// From the leader (or you, with `caller_thread` None). With "Ask me first" the leader's ask waits in the room.
    pub(crate) fn team_add_member(&mut self, team_id: Option<String>, caller_thread: Option<String>, spec: MemberSpec) -> Value {
        let Some(team_index) = self.team_index_for(team_id.as_deref(), caller_thread.as_deref()) else {
            return error("not in a team: team_add_member works only from a team's leader thread");
        };
        let team = &self.teams[team_index];
        let from_leader = caller_thread.as_deref().is_some_and(|thread_id| thread_id == team.leader_thread_id);
        if caller_thread.is_some() && !from_leader {
            return error("only the leader adds members; ask the leader in the room");
        }
        if !team.has_room_for_one_more() {
            return error(format!("the team is full ({} members); remove one first", team.max_size));
        }
        if spec.name.trim().is_empty() && spec.role.trim().is_empty() {
            return error("name or role is required");
        }
        if from_leader && team.growth == Growth::AskFirst {
            return self.request_member(team_index, spec);
        }
        match self.team_start_member(team_index, spec) {
            Ok(name) => {
                self.save_team(team_index);
                let thread_id = self.teams[team_index].member_by_name(&name).map(|member| member.thread_id.clone());
                json!({ "added": name, "threadId": thread_id })
            }
            Err(failure) => {
                self.save_team(team_index);
                error(failure)
            }
        }
    }

    fn request_member(&mut self, team_index: usize, spec: MemberSpec) -> Value {
        let team = &mut self.teams[team_index];
        let name = team.free_name(if spec.name.trim().is_empty() { &spec.role } else { &spec.name });
        let leader = team.leader().map(|member| member.name.clone()).unwrap_or_default();
        let role = if spec.role.trim().is_empty() { "Helper".to_string() } else { spec.role.trim().to_string() };
        let kind = PostKind::AddRequest { name: name.clone(), role: role.clone(), agent_id: spec.agent_id, model: spec.model, task: spec.task.trim().to_string(), status: RequestStatus::Waiting };
        let text = format!("{leader} wants to add {name} ({role})");
        let post_id = team.push(RoomPost { id: 0, from: leader, text, mentions: Vec::new(), at: now(), kind });
        agent::sounds::play(agent::sounds::Sound::ApprovalNeeded);
        self.save_team(team_index);
        json!({ "waiting": true, "postId": post_id, "note": "The user approves or declines this in the room; you get a message when they answer. Keep working meanwhile." })
    }

    /// Your Approve or Decline on a request card.
    pub(crate) fn team_answer_request(&mut self, team_id: String, post_id: u64, approve: bool) -> Value {
        let Some(team_index) = self.team_index_for(Some(&team_id), None) else { return error("no such team") };
        let name = match self.teams[team_index].room.iter().find(|post| post.id == post_id).map(|post| &post.kind) {
            Some(PostKind::AddRequest { name, .. }) => name.clone(),
            _ => return error("no such request"),
        };
        let spec = match self.teams[team_index].answer_request(post_id, approve) {
            Ok(spec) => spec,
            Err(problem) => return error(problem),
        };
        let leader_thread = self.teams[team_index].leader_thread_id.clone();
        let failure = match (approve, spec) {
            (false, _) => None,
            (true, None) => Some(format!("the team is full ({} members)", self.teams[team_index].max_size)),
            (true, Some(spec)) => self.team_start_member(team_index, spec).err(),
        };
        if approve && failure.is_some() {
            self.teams[team_index].decline_request(post_id);
        }
        self.send_internal_message(leader_thread, prompt::request_answered(&name, approve, failure.as_deref()));
        self.save_team(team_index);
        json!({ "teamId": team_id, "postId": post_id, "approved": approve && failure.is_none(), "error": failure })
    }

    /// Takes a helper off the team: its turn stops and its thread is archived. The leader stays.
    pub(crate) fn team_remove_member(&mut self, team_id: Option<String>, caller_thread: Option<String>, name: String) -> Value {
        let Some(team_index) = self.team_index_for(team_id.as_deref(), caller_thread.as_deref()) else { return error("not in a team") };
        let team = &mut self.teams[team_index];
        if caller_thread.as_deref().is_some_and(|thread_id| thread_id != team.leader_thread_id) {
            return error("only the leader (or the user) takes members off the team");
        }
        let Some(member) = team.remove_member(&name) else { return error(format!("no member '{name}' to remove (the leader stays)")) };
        team.note(&format!("{} left the team.", member.name), now());
        if let Some(thread_index) = self.thread_index_of(&member.thread_id) {
            self.cancel_turn(thread_index);
            self.threads[thread_index].archived = true;
        }
        self.save_team(team_index);
        self.save();
        json!({ "removed": member.name })
    }
}
