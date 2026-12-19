//! The thread's own composer, in team mode: "Message the team. @ to mention", posts go to the room,
//! and @ lists the members instead of files.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use crate::MiraiWindow;
use crate::composer_kit;
use crate::file_picker::{self, Suggestion};

/// "to everyone", or "to @Name" when the message starts with a mention.
fn audience(text: &str, names: &[String]) -> String {
    let first_word_mentions = text.trim_start().starts_with('@');
    match team::mentioned_names(text, names).first().filter(|_| first_word_mentions) {
        Some(name) => format!("to @{name}"),
        None => "to everyone".to_string(),
    }
}

impl MiraiWindow {
    pub(crate) fn render_team_composer(&self, team: &team::Team, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let composer_focus = self.composer.read(cx).focus_handle(cx);
        let focused = composer_focus.is_focused(window);
        if self.composer_focus_wanted.take() {
            window.focus(&composer_focus, cx);
        }
        self.sync_composer_draft(Some(&format!("team-room:{}", team.id)), window, cx);
        let text = self.composer.read(cx).value().to_string();
        let has_text = !text.trim().is_empty();
        let hint = (!has_text).then(|| div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child("Message the team. @ to mention"));
        let send = composer_kit::send_button("team-send", false, has_text, &theme).on_click(cx.listener(|this, _, window, cx| this.send_team_post(window, cx)));
        let team_chip = div().px_2().py(px(2.)).rounded(px(4.)).border_1().border_color(theme.border).text_xs().child("Team");
        let to_whom = div().font_family(theme.mono_font_family.clone()).text_size(px(11.)).text_color(theme.accent_foreground).child(audience(&text, &team.mention_names()));
        div().w_full().px_4().pb_2().pt_2().child(
            v_flex()
                .w_full()
                .max_w(ui::synara::CHAT_MAX_WIDTH)
                .mx_auto()
                .gap_1()
                .when(!self.file_suggestions.is_empty(), |column| column.child(self.render_member_suggestions(cx)))
                .child(composer_kit::composer_frame(
                    "team-composer-frame",
                    focused,
                    false,
                    &theme,
                    vec![
                        crate::composer_paste::wrap(composer_kit::text_area(&self.composer), &self.composer, "team-composer-drop").into_any_element(),
                        composer_kit::control_row()
                            .child(h_flex().flex_1().min_w_0().overflow_hidden().gap_2().items_center().child(team_chip).child(to_whom).children(hint))
                            .child(h_flex().flex_none().gap_2().items_center().children(crate::composer_mic::mic_button(&self.composer, &theme)).child(send))
                            .into_any_element(),
                    ],
                )),
        )
    }

    fn render_member_suggestions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let highlighted = self.file_highlight.min(self.file_suggestions.len().saturating_sub(1));
        let mut list = v_flex().w_full().py_1().rounded(theme.radius_lg).border_1().border_color(theme.border).bg(theme.popover).shadow_md();
        for (position, suggestion) in self.file_suggestions.iter().enumerate() {
            let chosen = suggestion.clone();
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("team-mention-{position}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .px_2()
                    .items_center()
                    .cursor_pointer()
                    .when(position == highlighted, |row| row.bg(theme.list_active))
                    .hover(|style| style.bg(theme.list_hover))
                    .child(div().text_sm().child(format!("@{}", suggestion.path)))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose_file(chosen.clone(), window, cx))),
            );
        }
        list
    }

    /// While the room is open, `@` lists the members (and You) matching what was typed.
    pub(crate) fn team_mention_suggestions(&self, text: &str) -> Option<Vec<Suggestion>> {
        let leader_thread_id = self.open_team_room()?;
        let query = file_picker::active_query(text)?.to_lowercase();
        let hub = self.hub.read();
        let names = hub.team_of_leader(&leader_thread_id)?.mention_names();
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
        self.hub.send(HubCall::TeamPost { team_id: Some(leader_thread_id), caller_thread: None, text });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn audience_follows_a_leading_mention() {
        let names = vec!["API".to_string(), "You".to_string()];
        assert_eq!(super::audience("@api can you", &names), "to @API");
        assert_eq!(super::audience("hey @API", &names), "to everyone");
        assert_eq!(super::audience("", &names), "to everyone");
    }
}
