//! The team room in place of the thread's conversation: "‹ Thread", the title and faces, then the posts.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use ui::kit::team_avatar::team_avatar_stack as avatar_stack;
use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn render_team_room(&self, team: &team::Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        self.follow_new_room_posts(team);
        let posts: Vec<AnyElement> = team.room.iter().map(|post| self.render_room_post(team, post, cx)).collect();
        let column = v_flex().w_full().max_w(ui::synara::CHAT_MAX_WIDTH).mx_auto().px_4().py_4().gap(px(16.)).children(posts);
        v_flex()
            .flex_1()
            .min_h_0()
            .child(self.render_room_header(team, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("team-room-posts").size_full().overflow_y_scroll().track_scroll(&self.team_room_scroll).child(column))
                    .vertical_scrollbar(&self.team_room_scroll),
            )
            .bg(theme.background)
    }

    fn render_room_header(&self, team: &team::Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let members: Vec<(String, f32)> = team.active_members().map(|member| (member.name.clone(), member.hue)).collect();
        let count = if members.len() == 1 { "1 member".to_string() } else { format!("{} members", members.len()) };
        h_flex()
            .h(px(36.))
            .flex_none()
            .px_3()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(
                div()
                    .id("team-room-back")
                    .text_size(px(13.))
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|style| style.text_color(theme.foreground))
                    .child("‹ Thread")
                    .on_click(cx.listener(|this, _, _, cx| this.leave_team_room(cx))),
            )
            .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child("Team room"))
            .child(avatar_stack(&members, px(22.), px(6.), theme.background, cx))
            .child(div().font_family(theme.mono_font_family.clone()).text_size(px(11.)).text_color(theme.muted_foreground).child(count))
            .child(div().flex_1())
            .when(team.paused, |row| row.child(div().font_family(theme.mono_font_family.clone()).text_size(px(11.)).text_color(theme.warning).child("paused")))
    }

    /// New posts while the room is open: scroll to the newest and count them as seen.
    fn follow_new_room_posts(&self, team: &team::Team) {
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
}

use gpui_kit::prelude::FluentBuilder as _;
