//! "API asks you": when a room post mentions @You (or @all), Mirai plays the mention sound and shows a toast at
//! the window's corner with Reply and Open room. No toast while that room is already open (the sound still plays).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::team_avatar::team_avatar as avatar;
use ui::kit::team_pieces::team_tones;

use super::icon;
use crate::MiraiWindow;

#[derive(Clone)]
pub(crate) struct MentionToast {
    pub leader_thread_id: String,
    pub post_id: u64,
    pub from: String,
    pub hue: f32,
    pub text: String,
}

/// The newest post after `seen` that asks you, if any.
pub(super) fn newest_ask(team: &team::Team, seen: u64) -> Option<&team::RoomPost> {
    team.room.iter().rev().take_while(|post| post.id > seen).find(|post| post.from != team::YOU && post.mentions_name(team::YOU))
}

impl MiraiWindow {
    /// Every frame: new posts that mention you make a sound and a toast. Posts there before Mirai saw the team don't.
    pub(crate) fn check_team_mentions(&mut self) {
        let open_room = self.open_team_room();
        let mut found: Vec<MentionToast> = Vec::new();
        {
            let hub = self.hub.read();
            for team in &hub.teams {
                let newest = team.next_post_id.saturating_sub(1);
                let Some(seen) = self.team_ui.pinged.insert(team.id.clone(), newest) else { continue };
                if newest <= seen {
                    continue;
                }
                if let Some(post) = newest_ask(team, seen) {
                    let hue = team.members.iter().find(|member| member.name == post.from).map(|member| member.hue).unwrap_or(team::YOU_HUE);
                    found.push(MentionToast { leader_thread_id: team.leader_thread_id.clone(), post_id: post.id, from: post.from.clone(), hue, text: post.text.clone() });
                }
            }
        }
        for toast in found {
            agent::sounds::play(agent::sounds::Sound::Mention);
            if open_room.as_deref() != Some(toast.leader_thread_id.as_str()) {
                self.team_ui.toast = Some(toast);
            }
        }
    }

    /// Opens the room the toast is about; with `reply`, your next message answers the post.
    fn open_toast_room(&mut self, reply: bool, cx: &mut Context<Self>) {
        let Some(toast) = self.team_ui.toast.take() else { return };
        self.chat_open = true;
        self.open_thread(toast.leader_thread_id.clone(), cx);
        self.join_team_room(toast.leader_thread_id, cx);
        if reply {
            self.reply_in_room(toast.post_id, cx);
        }
        cx.notify();
    }

    pub(crate) fn render_mention_toast(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.team_ui.toast.clone()?;
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let head = h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(div().flex_1().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child("Mirai · Team room"))
            .child(icon("volume", 13., theme.muted_foreground))
            .child(
                div()
                    .id("team-toast-close")
                    .cursor_pointer()
                    .child(icon("close", 13., theme.muted_foreground))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.team_ui.toast = None;
                        cx.notify();
                    })),
            );
        let body = h_flex()
            .w_full()
            .gap(px(10.))
            .items_start()
            .child(avatar(&toast.from, toast.hue, px(28.), cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::MEDIUM).child(format!("{} asks you", toast.from)))
                    .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).text_color(theme.muted_foreground).line_clamp(2).child(toast.text.clone())),
            );
        let buttons = h_flex()
            .gap(px(8.))
            .child(Button::new("team-toast-reply").primary().icon(ui::mirai_icon("reply")).label("Reply").on_click(cx.listener(|this, _, _, cx| this.open_toast_room(true, cx))))
            .child(Button::new("team-toast-open").outline().label("Open room").on_click(cx.listener(|this, _, _, cx| this.open_toast_room(false, cx))));
        Some(
            v_flex()
                .absolute()
                .right(px(16.))
                .bottom(px(40.))
                .w(px(340.))
                .p(px(14.))
                .gap(px(10.))
                .rounded(ui::kit::tokens::radius_2xl())
                .border_1()
                .border_color(tones.line)
                .bg(::theme::palette(cx).menu)
                .shadow_lg()
                .child(head)
                .child(body)
                .child(buttons)
                .child(gpui_kit::base::overlay::probe())
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn only_new_posts_that_ask_you_count() {
        let leader = team::Member { name: "Leader".into(), role: "Leader".into(), thread_id: "t".into(), agent_id: "a".into(), model: None, hue: 45., leader: true, removed: false, notes_version: 0 };
        let mut team = team::Team::new("x", leader, "task", team::Growth::Free, 4);
        let ask = team.post("Leader", "@You cookie or header?", 1);
        team.post("Leader", "working on it", 2);
        assert_eq!(newest_ask(&team, 0).map(|post| post.id), Some(ask));
        assert!(newest_ask(&team, ask).is_none());
    }
}
