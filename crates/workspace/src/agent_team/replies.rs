//! Threaded replies: under a top post, "3 replies · last 10:12", then each reply hanging off the post's face on a
//! tree line with rounded elbows. Replies use the same message layout.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use team::{RoomPost, Team};
use ui::kit::team_pieces::{elbow_row, team_tones};

use super::icon;
use crate::MiraiWindow;

/// Where the elbow meets a reply: the middle of its 28 px face, below the 6 px gap.
const ELBOW_AT: f32 = 6. + 14.;

impl MiraiWindow {
    pub(super) fn render_replies(&self, team: &Team, top: &RoomPost, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let replies: Vec<&RoomPost> = team.replies_to(top.id).collect();
        let count = replies.len();
        let last = replies.last().and_then(|reply| agent::thread::time_label(reply.at)).unwrap_or_default();
        let top_id = top.id;
        let summary = h_flex()
            .id(SharedString::from(format!("team-replies-{top_id}")))
            .pl(px(38.))
            .gap(px(6.))
            .items_center()
            .cursor_pointer()
            .child(icon("reply", 14., tones.accent))
            .child(div().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(tones.accent).child(if count == 1 { "1 reply".to_string() } else { format!("{count} replies") }))
            .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(format!("last {last}")))
            .on_click(cx.listener(move |this, _, _, cx| this.reply_in_room(top_id, cx)));
        let mut rows = v_flex().w_full().pl(px(13.));
        for (index, reply) in replies.iter().enumerate() {
            let message = self.render_room_message(team, reply, cx);
            rows = rows.child(elbow_row(message, index + 1 == count, px(ELBOW_AT), cx));
        }
        v_flex().w_full().mt(px(-8.)).gap(px(4.)).child(summary).child(rows).into_any_element()
    }
}
