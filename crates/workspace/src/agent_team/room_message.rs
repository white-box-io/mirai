//! One room post: a message (28 px face, coloured name, mono model and time, the text with file chips, then its
//! changes row or review findings), a join, a note from Mirai, a request card, or an event row.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use team::{PostKind, RoomPost, Team};
use ui::kit::team_avatar::{member_colors, team_avatar as avatar};
use ui::kit::team_pieces::team_tones;

use super::approval_card::Request;
use super::colors::hue_of;
use super::{icon, model_label};
use crate::MiraiWindow;

/// The end the hub adds to a cut turn-end post; it becomes a link to the member's thread.
const MORE_SUFFIX: &str = "… more in its thread";

/// The mono word after the name: the member's model, else its role ("leader"), "member" for you.
fn meta_word(hub: &hub::Hub, team: &Team, from: &str) -> String {
    if from == team::YOU {
        return "member".into();
    }
    match team.members.iter().find(|member| member.name == from) {
        Some(member) => {
            let model = model_label(hub, member);
            if model.is_empty() { member.role.to_lowercase() } else { model }
        }
        None => String::new(),
    }
}

/// A post that asks you something you have not answered yet: it gets a soft highlight.
fn asks_you(team: &Team, post: &RoomPost) -> bool {
    let your_last = team.room.iter().rev().find(|mine| mine.from == team::YOU).map(|mine| mine.id).unwrap_or(0);
    post.from != team::YOU && post.id > your_last && post.mentions_name(team::YOU)
}

impl MiraiWindow {
    pub(super) fn render_room_post(&self, team: &Team, post: &RoomPost, cx: &mut Context<Self>) -> AnyElement {
        match &post.kind {
            PostKind::Message | PostKind::Review { .. } => self.render_room_message(team, post, cx),
            PostKind::Join => render_join(team, post, cx),
            PostKind::Note => render_note(post, cx),
            PostKind::AddRequest { name, role, task, status, .. } => self.render_approval_card(Request { team, post, name, role, task, status: *status }, cx),
            PostKind::Handoff { .. } | PostKind::Approved { .. } | PostKind::Conflict { .. } | PostKind::Released { .. } => self.render_event_row(team, post, cx),
        }
    }

    pub(super) fn render_room_message(&self, team: &Team, post: &RoomPost, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mono = theme.mono_font_family.clone();
        let hue = hue_of(team, &post.from);
        let colors = member_colors(hue, cx);
        let meta = {
            let hub = self.hub.read();
            let time = agent::thread::time_label(post.at).unwrap_or_default();
            [meta_word(&hub, team, &post.from), time].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
        };
        let group = SharedString::from(format!("team-post-{}", post.id));
        let post_id = post.id;
        let reply = (post.reply_to.is_none() && matches!(post.kind, PostKind::Message)).then(|| {
            h_flex()
                .id(SharedString::from(format!("team-reply-{post_id}")))
                .gap(px(4.))
                .items_center()
                .invisible()
                .group_hover(group.clone(), |style| style.visible())
                .text_size(ui::kit::scale::TypeStyle::Small.size(cx))
                .text_color(theme.muted_foreground)
                .cursor_pointer()
                .hover(|style| style.text_color(theme.foreground))
                .child(icon("reply", 12., theme.muted_foreground))
                .child("Reply")
                .on_click(cx.listener(move |this, _, _, cx| this.reply_in_room(post_id, cx)))
        });
        let header = h_flex()
            .gap(px(8.))
            .items_baseline()
            .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(colors.name).child(post.from.clone()))
            .child(div().font_family(mono).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(meta))
            .child(div().flex_1())
            .children(reply);
        let (text, cut) = match post.text.strip_suffix(MORE_SUFFIX) {
            Some(head) => (head.trim_end().to_string(), true),
            None => (post.text.clone(), false),
        };
        let member_thread = team.members.iter().find(|member| member.name == post.from).map(|member| member.thread_id.clone());
        let more_link = cut.then(|| member_thread.clone()).flatten().map(|thread_id| {
            div()
                .id(SharedString::from(format!("team-more-{}", post.id)))
                .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
                .text_color(theme.link)
                .cursor_pointer()
                .hover(|style| style.underline())
                .child("More in its thread")
                .on_click(cx.listener(move |this, _, _, cx| this.open_thread(thread_id.clone(), cx)))
        });
        let changes = (!post.changes.is_empty()).then(|| self.render_changes_row(post, member_thread.clone(), cx));
        let review = match &post.kind {
            PostKind::Review { file, findings, .. } => Some(self.render_review_block(file, findings, cx)),
            _ => None,
        };
        let highlighted = asks_you(team, post);
        h_flex()
            .id(group.clone())
            .group(group)
            .w_full()
            .gap(px(10.))
            .items_start()
            .when(highlighted, |row| row.bg(tones.accent_soft).rounded(ui::kit::tokens::radius_md()).px(px(10.)).py(px(8.)).mx(px(-10.)))
            .child(avatar(&post.from, hue, px(28.), cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(header)
                    .child(self.render_post_body(&text, post.id, cx))
                    .children(more_link)
                    .child(v_flex().gap(px(4.)).pt(px(2.)).children(changes).children(review)),
            )
            .into_any_element()
    }

    /// Your next message answers this post (it hangs under the post's thread).
    pub(super) fn reply_in_room(&mut self, post_id: u64, cx: &mut Context<Self>) {
        self.team_ui.reply_to = Some(post_id);
        self.team_ui.tab = super::RoomTab::Chat;
        self.composer_focus_wanted.set(true);
        cx.notify();
    }
}

fn render_join(team: &Team, post: &RoomPost, cx: &App) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .gap_2()
        .items_center()
        .child(avatar(&post.from, hue_of(team, &post.from), px(20.), cx))
        .child(div().flex_1().min_w_0().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).text_color(theme.muted_foreground).child(post.text.clone()))
        .into_any_element()
}

fn render_note(post: &RoomPost, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div().w_full().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(theme.muted_foreground).child(post.text.clone()).into_any_element()
}
