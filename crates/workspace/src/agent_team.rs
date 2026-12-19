//! Agent teams in the window. A thread that leads a team shows the room bar above its composer; Join chat swaps
//! the conversation for the team room in the same tab ("‹ Thread" goes back). New teams start from the "+" menu.

mod approval_card;
mod colors;
mod room_bar;
mod room_composer;
mod room_message;
mod room_view;
mod setup_form;

use std::rc::Rc;

use crate::MiraiWindow;

/// What the bar needs: cheap to build on every frame, unlike a copy of the whole room.
pub(crate) struct TeamSummary {
    pub leader_thread_id: String,
    /// (name, hue) of active members, leader first.
    pub members: Vec<(String, f32)>,
    pub talking: usize,
    pub waits_for_you: usize,
    pub unseen: usize,
    pub tokens: u64,
    pub paused: bool,
}

impl MiraiWindow {
    /// The team whose room lives in `thread_id`, as the bar needs it.
    pub(crate) fn team_summary(&self, thread_id: &str) -> Option<TeamSummary> {
        let hub = self.hub.read();
        let team = hub.team_of_leader(thread_id)?;
        let members: Vec<&team::Member> = team.active_members().collect();
        let member_thread = |member: &team::Member| hub.thread(&member.thread_id);
        let talking = members.iter().filter(|member| member_thread(member).is_some_and(|thread| thread.is_busy())).count();
        let tokens = members.iter().filter_map(|member| member_thread(member).and_then(|thread| thread.context.used_tokens)).sum();
        Some(TeamSummary {
            leader_thread_id: team.leader_thread_id.clone(),
            members: members.iter().map(|member| (member.name.clone(), member.hue)).collect(),
            talking,
            waits_for_you: team.waits_for_you(),
            unseen: team.unseen_posts(),
            tokens,
            paused: team.paused,
        })
    }

    /// A copy of the team for the room view; only taken while the room is open.
    pub(crate) fn team_copy(&self, thread_id: &str) -> Option<Rc<team::Team>> {
        self.hub.read().team_of_leader(thread_id).cloned().map(Rc::new)
    }

    /// The leader thread whose room is open in the thread view, if the open thread is it.
    pub(crate) fn open_team_room(&self) -> Option<String> {
        let selected = self.selected_thread.as_deref()?;
        self.team_room_open.as_deref().filter(|open| *open == selected).map(String::from)
    }

    pub(crate) fn join_team_room(&mut self, leader_thread_id: String, cx: &mut gpui_kit::Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::PanelOpen);
        self.hub.send(hub::HubCall::TeamSeen { team_id: leader_thread_id.clone() });
        self.team_room_open = Some(leader_thread_id);
        self.composer_focus_wanted.set(true);
        cx.notify();
    }

    pub(crate) fn leave_team_room(&mut self, cx: &mut gpui_kit::Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::PanelClose);
        self.team_room_open = None;
        self.file_suggestions.clear();
        cx.notify();
    }
}

/// "4 agents talking · 1 waits for you · 42k tokens".
pub(crate) fn summary_line(summary: &TeamSummary) -> String {
    let mut parts = Vec::new();
    if summary.paused {
        parts.push("paused".to_string());
    }
    let agents = |count: usize| if count == 1 { "1 agent".to_string() } else { format!("{count} agents") };
    parts.push(if summary.talking == 0 { format!("{} idle", agents(summary.members.len())) } else { format!("{} talking", agents(summary.talking)) });
    if summary.waits_for_you > 0 {
        parts.push(format!("{} waits for you", summary.waits_for_you));
    }
    if summary.tokens >= 1000 {
        parts.push(format!("{}k tokens", summary.tokens / 1000));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(talking: usize, waits: usize, tokens: u64) -> TeamSummary {
        TeamSummary { leader_thread_id: "t".into(), members: vec![("Leader".into(), 45.), ("API".into(), 182.)], talking, waits_for_you: waits, unseen: 0, tokens, paused: false }
    }

    #[test]
    fn the_bar_line_says_who_talks_and_who_waits() {
        assert_eq!(summary_line(&summary(0, 0, 0)), "2 agents idle");
        assert_eq!(summary_line(&summary(1, 1, 42_500)), "1 agent talking · 1 waits for you · 42k tokens");
    }
}
