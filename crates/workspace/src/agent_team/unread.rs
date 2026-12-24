//! "new since 10:05 · 6 posts": the line above the first post you had not seen when the room opened, and the jump
//! pill that floats above the composer while you are scrolled up ("@ 1 mention ↓").

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use team::Team;
use ui::kit::team_pieces::team_tones;

use super::icon;
use crate::MiraiWindow;

/// Posts from others from `from` on.
fn new_posts(team: &Team, from: u64) -> usize {
    team.room.iter().filter(|post| post.id >= from && post.from != team::YOU).count()
}

/// Posts that @mention you after your last post.
fn open_mentions(team: &Team) -> usize {
    let your_last = team.room.iter().rev().find(|post| post.from == team::YOU).map(|post| post.id).unwrap_or(0);
    team.room.iter().filter(|post| post.id > your_last && post.from != team::YOU && post.mentions_name(team::YOU)).count()
}

impl MiraiWindow {
    pub(super) fn render_unread_line(&self, team: &Team, from: u64, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let since = team.room.iter().find(|post| post.id == from).and_then(|post| agent::thread::time_label(post.at)).unwrap_or_default();
        let count = new_posts(team, from);
        let label = if count == 1 { format!("new since {since} · 1 post") } else { format!("new since {since} · {count} posts") };
        let line = || div().flex_1().h(px(1.)).bg(tones.accent);
        h_flex()
            .w_full()
            .gap(px(10.))
            .items_center()
            .child(line())
            .child(div().flex_none().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.accent).child(label))
            .child(line())
            .into_any_element()
    }

    pub(super) fn render_jump_pill(&self, team: &Team, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.room_scrolled_up() {
            return None;
        }
        let theme = cx.theme().clone();
        let mentions = open_mentions(team);
        let (lead, label) = match mentions {
            0 => (None, "Latest".to_string()),
            1 => (Some("at-sign"), "1 mention".to_string()),
            count => (Some("at-sign"), format!("{count} mentions")),
        };
        let ink = theme.foreground;
        let paper = theme.background;
        let pill = h_flex()
            .id("team-jump")
            .h(px(28.))
            .px(px(12.))
            .gap(px(8.))
            .items_center()
            .rounded(px(14.))
            .bg(ink)
            .text_color(paper)
            .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
            .font_weight(FontWeight::MEDIUM)
            .shadow_md()
            .cursor_pointer()
            .children(lead.map(|name| icon(name, 14., paper)))
            .child(label)
            .child(icon("arrow-down", 14., paper))
            .on_click(cx.listener(|this, _, _, cx| {
                this.team_room_scroll.scroll_to_bottom();
                cx.notify();
            }));
        Some(h_flex().absolute().bottom(px(12.)).left_0().right_0().justify_center().child(pill).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn mentions_count_only_after_your_last_post() {
        let leader = team::Member { name: "Leader".into(), role: "Leader".into(), thread_id: "t".into(), agent_id: "a".into(), model: None, hue: 45., leader: true, removed: false, notes_version: 0 };
        let mut team = Team::new("x", leader, "task", team::Growth::Free, 4);
        team.post("Leader", "@You which db?", 1);
        assert_eq!(open_mentions(&team), 1);
        team.post(team::YOU, "postgres", 2);
        assert_eq!(open_mentions(&team), 0);
        assert_eq!(new_posts(&team, 1), 1);
    }
}
