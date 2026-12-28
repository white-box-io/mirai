//! The team room in place of the thread's conversation: the head with its tabs, then the open tab. Chat is the feed:
//! top posts with their replies, the "new since" line, typing rows and the jump pill. A file's diff opens beside.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use team::{RoomPost, Team};

use super::RoomTab;
use crate::MiraiWindow;

thread_local! {
    /// Whether the feed was scrolled up at the last scroll event (the jump pill shows then).
    static ROOM_SCROLLED_UP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The room column: 560 wide in the design, centred like the chat.
pub(super) fn room_column() -> Div {
    v_flex().w_full().max_w(ui::synara::CHAT_MAX_WIDTH).mx_auto().px(px(20.)).pt(px(16.)).pb(px(20.))
}

/// A top post: not a reply, or a reply whose top post dropped off the room.
fn is_top_post(team: &Team, post: &RoomPost) -> bool {
    post.reply_to.is_none_or(|root| !team.room.iter().any(|top| top.id == root))
}

impl MiraiWindow {
    pub(crate) fn render_team_room(&self, team: &Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let changed_files = self.room_changed_file_count(team);
        let body = match self.team_ui.tab {
            RoomTab::Chat => self.render_room_chat(team, cx).into_any_element(),
            RoomTab::Plan => self.render_plan_tab(team, cx).into_any_element(),
            RoomTab::Notes => self.render_notes_tab(team, cx).into_any_element(),
            RoomTab::Changes => self.render_changes_tab(team, cx).into_any_element(),
        };
        let diff = self.team_ui.diff.clone().map(|(thread_id, path)| self.render_diff_panel(&thread_id, &path, cx));
        v_flex()
            .flex_1()
            .min_h_0()
            .bg(palette.panel)
            .child(self.render_room_header(team, changed_files, cx))
            .child(h_flex().flex_1().min_h_0().w_full().child(div().relative().flex_1().min_w_0().h_full().child(body)).children(diff))
    }

    fn render_room_chat(&self, team: &Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.follow_new_room_posts(team);
        let mut feed: Vec<AnyElement> = Vec::new();
        for post in team.room.iter().filter(|post| is_top_post(team, post)) {
            if Some(post.id) == self.team_ui.unread_from {
                feed.push(self.render_unread_line(team, post.id, cx));
            }
            let row = self.render_room_post(team, post, cx);
            // The newest post rises in as it arrives; older ones stay still.
            let newest = post.id + 1 >= team.next_post_id;
            feed.push(if newest { ui::motion::row_enter(div().w_full().child(row), SharedString::from(format!("team-post-enter-{}", post.id))) } else { row });
            if team.replies_to(post.id).next().is_some() {
                feed.push(self.render_replies(team, post, cx));
            }
        }
        feed.extend(self.render_typing_rows(team, cx));
        let column = room_column().gap(px(14.)).children(feed);
        let pill = self.render_jump_pill(team, cx);
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("team-room-posts")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.team_room_scroll)
                    // Redraw the window only when the jump pill should appear or go, not on every scroll step.
                    .on_scroll(cx.listener(|this, _, _, cx| {
                        let up = this.room_scrolled_up();
                        if ROOM_SCROLLED_UP.with(|last| last.replace(up)) != up {
                            cx.notify();
                        }
                    }))
                    .child(column),
            )
            .vertical_scrollbar(&self.team_room_scroll)
            .children(pill)
    }

    /// New posts while the room is open: scroll to the newest and count them as seen.
    fn follow_new_room_posts(&self, team: &Team) {
        let newest = team.next_post_id;
        if self.team_room_newest.get() == newest {
            return;
        }
        self.team_room_newest.set(newest);
        self.team_room_scroll.scroll_to_bottom();
        if team.unseen_posts() > 0 {
            self.hub.send(hub::HubCall::TeamSeen { team_id: team.id.clone() });
        }
    }

    /// True when the feed is scrolled up away from the newest post.
    pub(super) fn room_scrolled_up(&self) -> bool {
        let offset = -f32::from(self.team_room_scroll.offset().y);
        let max = f32::from(self.team_room_scroll.max_offset().y);
        max - offset > 48.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn a_reply_whose_top_post_is_gone_is_shown_as_a_top_post() {
        let leader = team::Member { name: "Leader".into(), role: "Leader".into(), thread_id: "t".into(), agent_id: "a".into(), model: None, hue: 45., leader: true, removed: false, notes_version: 0 };
        let mut team = Team::new("x", leader, "task", team::Growth::Free, 4);
        let top = team.post("Leader", "hi", 1);
        let reply = team.post_reply("You", "yo", Some(top), 2);
        let reply_post = team.room.iter().find(|post| post.id == reply).unwrap().clone();
        assert!(!is_top_post(&team, &reply_post));
        team.room.retain(|post| post.id != top);
        assert!(is_top_post(&team, &reply_post));
    }
}
