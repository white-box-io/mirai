//! The thread's own composer, in team mode. On Chat: "Message the team. @ to mention", posts go to the room, and @
//! lists @all, the roles and the members. On Notes: "Add a note for the whole team" with Decision · Fact · To do.
//! Plan and Changes have no composer.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;
use team::NoteKind;
use ui::kit::team_pieces::{OnSegment, segmented, team_tones};

use super::{RoomTab, icon};
use crate::MiraiWindow;
use crate::composer_kit;
use crate::file_picker::{self, Suggestion};

/// "to everyone", "to @Name" when the message starts with a mention, "mentions" while it names someone further on.
fn audience(text: &str, names: &[String]) -> String {
    let mentioned = team::mentioned_names(text, names);
    let first_word_mentions = text.trim_start().starts_with('@');
    match mentioned.first() {
        Some(name) if first_word_mentions => format!("to @{name}"),
        Some(_) => "mentions".to_string(),
        None if text.trim_end().ends_with('@') || file_picker::active_query(text).is_some() => "mentions".to_string(),
        None => "to everyone".to_string(),
    }
}

/// A to-do that starts with "@Name" is for that member: (owner, the rest of the text).
fn todo_owner(text: &str, names: &[String]) -> (Option<String>, String) {
    let trimmed = text.trim_start();
    match team::mentioned_names(trimmed, names).first().filter(|_| trimmed.starts_with('@')) {
        Some(name) => {
            let rest = trimmed[1..].trim_start_matches('"');
            let rest = rest.get(name.len()..).unwrap_or_default().trim_start_matches('"').trim();
            (Some(name.clone()), rest.to_string())
        }
        None => (None, trimmed.to_string()),
    }
}

impl MiraiWindow {
    pub(crate) fn render_team_composer(&self, team: &team::Team, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let notes = match self.team_ui.tab {
            RoomTab::Chat => false,
            RoomTab::Notes => true,
            RoomTab::Plan | RoomTab::Changes => return None,
        };
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let composer_focus = self.composer.read(cx).focus_handle(cx);
        let focused = composer_focus.is_focused(window);
        if self.composer_focus_wanted.take() {
            window.focus(&composer_focus, cx);
        }
        let draft_key = if notes { format!("team-notes:{}", team.id) } else { format!("team-room:{}", team.id) };
        self.sync_composer_draft(Some(&draft_key), window, cx);
        let text = self.composer.read(cx).value().to_string();
        let has_text = !text.trim().is_empty();
        let placeholder = if notes {
            "Add a note for the whole team"
        } else if team.waiting_for_first_message {
            "Tell the team what to do. It starts with this message."
        } else {
            "Message the team. @ to mention"
        };
        let hint = (!has_text).then(|| div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(placeholder));
        let send = composer_kit::send_button("team-send", false, has_text, cx).on_click(cx.listener(|this, _, window, cx| this.send_team_post(window, cx)));
        let left: AnyElement = if notes {
            let active = NoteKind::ALL.iter().position(|kind| Some(*kind) == self.team_ui.note_kind).unwrap_or(1);
            let segments: Vec<(String, Option<String>)> = NoteKind::ALL.iter().map(|kind| (kind.picker_label().to_string(), None)).collect();
            let view = cx.entity().downgrade();
            let on_select: OnSegment = Rc::new(move |index, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.team_ui.note_kind = Some(NoteKind::ALL[index]);
                    cx.notify();
                });
            });
            h_flex().flex_1().min_w_0().gap_2().items_center().child(segmented("team-note-kind", &segments, active, on_select, cx)).children(hint).into_any_element()
        } else {
            let replying = self.team_ui.reply_to.and_then(|id| team.room.iter().find(|post| post.id == id)).map(|post| post.from.clone());
            let target = match &replying {
                Some(name) => format!("reply to @{name}"),
                None => audience(&text, &team.mention_names()),
            };
            let cancel_reply = replying.is_some().then(|| {
                div()
                    .id("team-reply-cancel")
                    .cursor_pointer()
                    .child(icon("close", 12., theme.muted_foreground))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.team_ui.reply_to = None;
                        cx.notify();
                    }))
            });
            h_flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .gap_2()
                .items_center()
                .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::MEDIUM).child("Team"))
                .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.accent).child(target))
                .children(cancel_reply)
                .children(hint)
                .into_any_element()
        };
        let suggestions = (!notes && !self.file_suggestions.is_empty()).then(|| self.render_member_suggestions(team, cx));
        Some(
            div()
                .w_full()
                .px_4()
                .pb_2()
                .pt_2()
                .child(
                    v_flex()
                        .w_full()
                        .max_w(ui::synara::CHAT_MAX_WIDTH)
                        .mx_auto()
                        .gap_1()
                        .children(suggestions)
                        .child(composer_kit::composer_frame(
                            focused,
                            vec![
                                crate::composer_paste::wrap(composer_kit::text_area(&self.composer), &self.composer, "team-composer-drop").into_any_element(),
                                composer_kit::control_row(&self.team_composer_row_width).child(left).child(h_flex().flex_none().gap_2().items_center().children(crate::composer_mic::mic_button(&self.composer, &theme)).child(send)).into_any_element(),
                            ],
                            None,
                            cx,
                        )),
                )
                .into_any_element(),
        )
    }

    /// The @ list: @all ("wake everyone · 4"), roles ("role · API, Tester"), then members and You.
    fn render_member_suggestions(&self, team: &team::Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let groups = team.role_groups();
        let highlighted = self.file_highlight.min(self.file_suggestions.len().saturating_sub(1));
        let mut list = v_flex().w_full().p(px(4.)).rounded(ui::kit::tokens::radius_2xl()).border_1().border_color(tones.line).bg(::theme::palette(cx).menu).shadow_md();
        for (position, suggestion) in self.file_suggestions.iter().enumerate() {
            let chosen = suggestion.clone();
            let name = suggestion.path.clone();
            let (glyph, detail) = if name == team::MENTION_ALL {
                ("users", format!("wake everyone · {}", team.active_members().count()))
            } else if let Some((_, members)) = groups.iter().find(|(tag, _)| *tag == name) {
                ("users", format!("role · {}", members.join(", ")))
            } else {
                let role = team.member_by_name(&name).map(|member| member.role.to_lowercase()).unwrap_or_else(|| "you".into());
                ("at-sign", role)
            };
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("team-mention-{position}")))
                    .h(px(30.))
                    .px(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(ui::kit::tokens::radius_md())
                    .cursor_pointer()
                    .when(position == highlighted, |row| row.bg(tones.track))
                    .hover(|style| style.bg(tones.card))
                    .child(icon(glyph, 14., theme.muted_foreground))
                    .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::MEDIUM).child(format!("@{name}")))
                    .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(detail))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose_file(chosen.clone(), window, cx))),
            );
        }
        list
    }

    /// While the room is open, `@` lists @all, the roles and the members (and You) matching what was typed.
    pub(crate) fn team_mention_suggestions(&self, text: &str) -> Option<Vec<Suggestion>> {
        let leader_thread_id = self.open_team_room()?;
        if self.team_ui.tab != RoomTab::Chat {
            return Some(Vec::new());
        }
        let query = file_picker::active_query(text)?.to_lowercase();
        let hub = self.hub.read();
        let team = hub.team_of_leader(&leader_thread_id)?;
        let mut names = vec![team::MENTION_ALL.to_string()];
        names.extend(team.role_groups().into_iter().map(|(tag, _)| tag));
        names.extend(team.mention_names());
        Some(names.into_iter().filter(|name| name.to_lowercase().starts_with(&query)).map(|path| Suggestion { path, is_folder: false }).collect())
    }

    pub(crate) fn send_team_post(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(leader_thread_id) = self.open_team_room() else { return };
        let text = self.composer.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
        self.file_suggestions.clear();
        agent::sounds::play(agent::sounds::Sound::Sent);
        match self.team_ui.tab {
            RoomTab::Notes => {
                let kind = self.team_ui.note_kind.unwrap_or(NoteKind::Fact);
                let names = self.hub.read().team_of_leader(&leader_thread_id).map(|team| team.mention_names()).unwrap_or_default();
                let (owner, text) = if kind == NoteKind::Todo { todo_owner(&text, &names) } else { (None, text) };
                self.hub.send(HubCall::TeamNoteAdd { team_id: Some(leader_thread_id), caller_thread: None, kind, text, owner });
            }
            _ => {
                let reply_to = self.team_ui.reply_to.take();
                self.hub.send(HubCall::TeamPost { team_id: Some(leader_thread_id), caller_thread: None, text, reply_to });
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn audience_follows_a_leading_mention() {
        let names = vec!["API".to_string(), "You".to_string()];
        assert_eq!(audience("@api can you", &names), "to @API");
        assert_eq!(audience("hey @API", &names), "mentions");
        assert_eq!(audience("", &names), "to everyone");
    }

    #[core::prelude::v1::test]
    fn a_todo_starting_with_a_name_is_for_that_member() {
        let names = vec!["Tester".to_string(), "You".to_string()];
        assert_eq!(todo_owner("@Tester add expiry tests", &names), (Some("Tester".into()), "add expiry tests".into()));
        assert_eq!(todo_owner("rotate tokens", &names), (None, "rotate tokens".into()));
    }
}
