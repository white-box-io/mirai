//! One room post: a message (face, coloured name, role and time, then the text), a join, a note from Mirai,
//! or a request card.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use team::{PostKind, RoomPost, Team};

use super::approval_card::Request;
use super::colors::hue_of;
use ui::kit::team_avatar::{member_colors, team_avatar as avatar};
use crate::MiraiWindow;

/// The end the hub adds to a cut turn-end post; it becomes a link to the member's thread.
const MORE_SUFFIX: &str = "… more in its thread";

fn role_of(team: &Team, from: &str) -> String {
    if from == team::YOU {
        return String::new();
    }
    team.members.iter().find(|member| member.name == from).map(|member| member.role.clone()).unwrap_or_default()
}

impl MiraiWindow {
    pub(super) fn render_room_post(&self, team: &Team, post: &RoomPost, cx: &mut Context<Self>) -> AnyElement {
        match &post.kind {
            PostKind::Message => self.render_room_message(team, post, cx),
            PostKind::Join => render_join(team, post, cx),
            PostKind::Note => render_note(post, cx),
            PostKind::AddRequest { name, role, task, status, .. } => self.render_approval_card(Request { team, post, name, role, task, status: *status }, cx),
        }
    }

    fn render_room_message(&self, team: &Team, post: &RoomPost, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mono = theme.mono_font_family.clone();
        let hue = hue_of(team, &post.from);
        let colors = member_colors(hue, cx);
        let role = role_of(team, &post.from);
        let time = agent::thread::time_label(post.at).unwrap_or_default();
        let meta = [role, time].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
        let header = h_flex()
            .gap_2()
            .items_baseline()
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(colors.name).child(post.from.clone()))
            .child(div().font_family(mono).text_size(px(11.)).text_color(theme.muted_foreground).child(meta));
        let (text, cut) = match post.text.strip_suffix(MORE_SUFFIX) {
            Some(head) => (head.trim_end().to_string(), true),
            None => (post.text.clone(), false),
        };
        let member_thread = team.members.iter().find(|member| member.name == post.from).map(|member| member.thread_id.clone());
        let more_link = cut.then_some(member_thread).flatten().map(|thread_id| {
            div()
                .id(SharedString::from(format!("team-more-{}", post.id)))
                .text_size(px(13.))
                .text_color(theme.link)
                .cursor_pointer()
                .hover(|style| style.underline())
                .child("More in its thread")
                .on_click(cx.listener(move |this, _, _, cx| this.open_thread(thread_id.clone(), cx)))
        });
        h_flex()
            .w_full()
            .gap(px(10.))
            .items_start()
            .child(avatar(&post.from, hue, px(28.), cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(header)
                    .child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(text))
                    .children(more_link),
            )
            .into_any_element()
    }
}

fn render_join(team: &Team, post: &RoomPost, cx: &App) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .gap_2()
        .items_center()
        .child(avatar(&post.from, hue_of(team, &post.from), px(20.), cx))
        .child(div().flex_1().min_w_0().text_size(px(13.)).text_color(theme.muted_foreground).child(post.text.clone()))
        .into_any_element()
}

fn render_note(post: &RoomPost, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div().w_full().font_family(theme.mono_font_family.clone()).text_size(px(11.)).text_color(theme.muted_foreground).child(post.text.clone()).into_any_element()
}
