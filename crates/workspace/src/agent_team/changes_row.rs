//! "Changed 10 files +120 −40": one collapsed row under a turn-end post (no code dumps in chat). Open, it lists the
//! files on a tree line (three, then "N more"); a file opens its diff in the side panel.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use team::RoomPost;
use ui::kit::team_pieces::{team_tones, tree_line};

use super::icon;
use crate::MiraiWindow;

/// Files shown before "N more".
const SHOWN_FILES: usize = 3;

/// "+120" "−40" in mono, ok and bad.
pub(super) fn plus_minus(added: usize, removed: usize, cx: &App) -> Div {
    let theme = cx.theme();
    let tones = team_tones(cx);
    h_flex()
        .flex_none()
        .gap(px(6.))
        .font_family(theme.mono_font_family.clone())
        .text_size(ui::kit::scale::TypeStyle::Small.size(cx))
        .child(div().text_color(tones.ok).child(format!("+{added}")))
        .child(div().text_color(tones.bad).child(format!("\u{2212}{removed}")))
}

impl MiraiWindow {
    pub(super) fn render_changes_row(&self, post: &RoomPost, member_thread: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let post_id = post.id;
        let open = self.team_ui.open_changes.contains(&post_id);
        let (added, removed) = post.changes.iter().fold((0, 0), |(added, removed), file| (added + file.added, removed + file.removed));
        let count = post.changes.len();
        let label = if count == 1 { "Changed 1 file".to_string() } else { format!("Changed {count} files") };
        let row = h_flex()
            .id(SharedString::from(format!("team-changes-{post_id}")))
            .flex_none()
            .px(px(10.))
            .py(px(6.))
            .gap(px(8.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .border_1()
            .border_color(tones.line)
            .bg(tones.card)
            .cursor_pointer()
            .hover(|style| style.bg(tones.track))
            .child(icon("file", 14., theme.muted_foreground))
            .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::MEDIUM).child(label))
            .child(plus_minus(added, removed, cx))
            .child(icon(if open { "chevron-up" } else { "chevron-down" }, 14., theme.muted_foreground))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.team_ui.open_changes.remove(&post_id) {
                    this.team_ui.open_changes.insert(post_id);
                }
                cx.notify();
            }));
        let cwd = member_thread.as_deref().and_then(|thread_id| self.hub.read().thread(thread_id).map(|thread| thread.cwd.clone())).unwrap_or_default();
        let list = open.then(|| {
            let show_all = self.team_ui.all_files.contains(&post_id);
            let shown = if show_all { count } else { count.min(SHOWN_FILES) };
            let mut rows: Vec<AnyElement> = post.changes[..shown]
                .iter()
                .enumerate()
                .map(|(index, file)| {
                    let target = member_thread.clone().map(|thread_id| (thread_id, file.path.clone()));
                    h_flex()
                        .id(SharedString::from(format!("team-change-{post_id}-{index}")))
                        .w_full()
                        .py(px(5.))
                        .gap(px(8.))
                        .items_center()
                        .cursor_pointer()
                        .hover(|style| style.bg(tones.card))
                        .child(div().flex_1().min_w_0().truncate().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Small.size(cx)).child(hub::relative_path(&file.path, &cwd)))
                        .child(plus_minus(file.added, file.removed, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.team_ui.diff = target.clone();
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            if shown < count {
                rows.push(
                    div()
                        .id(SharedString::from(format!("team-change-more-{post_id}")))
                        .py(px(5.))
                        .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
                        .text_color(theme.muted_foreground)
                        .cursor_pointer()
                        .hover(|style| style.text_color(theme.foreground))
                        .child(format!("{} more", count - shown))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.team_ui.all_files.insert(post_id);
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
            tree_line(rows, cx)
        });
        v_flex().w_full().gap(px(6.)).items_start().child(row).when_some(list, |column, list| column.child(list)).into_any_element()
    }
}
