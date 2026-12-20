//! Agent teams in the window. A thread that leads a team shows the room bar above its composer; Join chat swaps
//! the conversation for the team room in the same tab ("‹ Thread" goes back). The room has four tabs: Chat, Plan,
//! Notes and Changes. New teams open as a "New team" tab from the "+" menu.

mod approval_card;
mod changes_row;
mod changes_tab;
mod colors;
mod diff_panel;
mod event_rows;
mod mention_toast;
mod new_team;
mod notes_tab;
mod plan_tab;
mod post_body;
mod replies;
mod review_block;
mod room_bar;
mod room_composer;
mod room_message;
mod room_tabs;
mod room_view;
mod typing_row;
mod unread;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::component::Icon;
use gpui_kit::{Entity, Hsla, Styled as _, px};

use crate::MiraiWindow;

pub(crate) use new_team::is_new_team_tab;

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

/// The room's tabs (segmented, in the room head).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RoomTab {
    #[default]
    Chat,
    Plan,
    Notes,
    Changes,
}

impl RoomTab {
    pub(crate) const ALL: [RoomTab; 4] = [RoomTab::Chat, RoomTab::Plan, RoomTab::Notes, RoomTab::Changes];

    pub(crate) fn label(self) -> &'static str {
        match self {
            RoomTab::Chat => "Chat",
            RoomTab::Plan => "Plan",
            RoomTab::Notes => "Notes",
            RoomTab::Changes => "Changes",
        }
    }
}

/// The room's view state: open tab, open changes rows, the diff side panel, the notes picker, the unread line,
/// the post being answered, the @You toast, and the New team page.
#[derive(Default)]
pub(crate) struct RoomUi {
    pub tab: RoomTab,
    /// Posts whose "Changed N files" row is open.
    pub open_changes: HashSet<u64>,
    /// Posts whose file list shows every file, not just the first three.
    pub all_files: HashSet<u64>,
    /// (member thread id, file path) whose diff shows in the side panel.
    pub diff: Option<(String, String)>,
    /// The kind picked in the Notes composer (None = Fact).
    pub note_kind: Option<team::NoteKind>,
    /// The first post you had not seen when the room opened (the "new since" line goes above it).
    pub unread_from: Option<u64>,
    /// The post your next message answers.
    pub reply_to: Option<u64>,
    pub toast: Option<mention_toast::MentionToast>,
    /// Per team: the newest post already checked for @You.
    pub pinged: HashMap<String, u64>,
    pub new_team: Option<Entity<new_team::NewTeamPage>>,
}

/// gpui-kit draws an icon at 75% of the size it is given (see `ui::ICON_BUTTON`).
const ICON_DRAWN_SHARE: f32 = 0.75;

/// One of Mirai's icons drawn `size` px across (the design's icon size), in `color`.
pub(super) fn icon(name: &'static str, size: f32, color: Hsla) -> Icon {
    ui::mirai_icon(name).size(px(size / ICON_DRAWN_SHARE)).text_color(color)
}

/// "Gemini 4" for a member: the name of the model its thread runs, else the model id, else empty.
pub(super) fn model_label(hub: &hub::Hub, member: &team::Member) -> String {
    let Some(thread) = hub.thread(&member.thread_id) else { return member.model.clone().unwrap_or_default() };
    let id = thread.model.clone().or_else(|| thread.wanted_model.clone()).or_else(|| member.model.clone()).unwrap_or_default();
    thread.models.iter().find(|(model_id, _)| *model_id == id).map(|(_, name)| name.clone()).unwrap_or(id)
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
        let unread_from = self.hub.read().team_of_leader(&leader_thread_id).and_then(|team| team.room.iter().find(|post| post.id > team.seen_post_id && post.from != team::YOU).map(|post| post.id));
        self.team_ui.unread_from = unread_from;
        self.team_ui.tab = RoomTab::Chat;
        self.team_ui.diff = None;
        self.team_ui.reply_to = None;
        self.hub.send(hub::HubCall::TeamSeen { team_id: leader_thread_id.clone() });
        self.team_room_open = Some(leader_thread_id);
        self.composer_focus_wanted.set(true);
        cx.notify();
    }

    pub(crate) fn leave_team_room(&mut self, cx: &mut gpui_kit::Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::PanelClose);
        self.team_room_open = None;
        self.team_ui.diff = None;
        self.team_ui.reply_to = None;
        self.file_suggestions.clear();
        cx.notify();
    }

    pub(crate) fn set_room_tab(&mut self, tab: RoomTab, cx: &mut gpui_kit::Context<Self>) {
        if self.team_ui.tab != tab {
            agent::sounds::play(agent::sounds::Sound::TabSwitch);
            self.team_ui.tab = tab;
            self.team_ui.diff = None;
            self.team_room_newest.set(0);
            cx.notify();
        }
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
