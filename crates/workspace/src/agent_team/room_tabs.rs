//! The room head, one row: "‹ Thread", "Team room", the segmented tabs (Chat · Plan · Notes · Changes N), a spacer,
//! the face stack and the member count. Nothing else; at narrow widths the title truncates first.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::team_avatar::team_avatar_stack as avatar_stack;
use ui::kit::team_pieces::{OnSegment, segmented};

use super::{RoomTab, icon};
use crate::MiraiWindow;

impl MiraiWindow {
    pub(super) fn render_room_header(&self, team: &team::Team, changed_files: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let members: Vec<(String, f32)> = team.active_members().map(|member| (member.name.clone(), member.hue)).collect();
        let segments: Vec<(String, Option<String>)> = RoomTab::ALL
            .iter()
            .map(|tab| (tab.label().to_string(), (*tab == RoomTab::Changes && changed_files > 0).then(|| changed_files.to_string())))
            .collect();
        let active = RoomTab::ALL.iter().position(|tab| *tab == self.team_ui.tab).unwrap_or(0);
        let view = cx.entity().downgrade();
        let on_select: OnSegment = Rc::new(move |index, _, cx| {
            let tab = RoomTab::ALL[index];
            let _ = view.update(cx, |this, cx| this.set_room_tab(tab, cx));
        });
        h_flex()
            .h(px(44.))
            .flex_none()
            .px(px(20.))
            .gap(px(12.))
            .items_center()
            .child(
                h_flex()
                    .id("team-room-back")
                    .flex_none()
                    .gap(px(4.))
                    .items_center()
                    .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|style| style.text_color(theme.foreground))
                    .child(icon("chevron-left", 14., theme.muted_foreground))
                    .child("Thread")
                    .on_click(cx.listener(|this, _, _, cx| this.leave_team_room(cx))),
            )
            .child(div().min_w(px(40.)).truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).child("Team room"))
            .child(segmented("team-room-tabs", &segments, active, on_select, cx))
            .child(div().flex_1())
            .when(team.paused, |row| row.child(div().flex_none().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(theme.warning).child("paused")))
            .child(avatar_stack(&members, px(22.), px(6.), ::theme::palette(cx).panel, cx))
            .child(div().flex_none().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(theme.muted_foreground).child(members.len().to_string()))
    }
}
