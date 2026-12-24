//! The Changes tab: every file the members changed, grouped by member (face, name, "N files +a −d"), each file
//! on a tree line. A file opens its diff in the side panel. The tab's count is the number of files.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use team::Team;
use ui::kit::team_avatar::{member_colors, team_avatar as avatar};
use ui::kit::team_pieces::{team_tones, tree_line};

use super::changes_row::plus_minus;
use super::room_view::room_column;
use crate::MiraiWindow;

struct MemberChanges {
    name: String,
    hue: f32,
    thread_id: String,
    cwd: String,
    /// (path, added, removed)
    files: Vec<(String, usize, usize)>,
}

impl MiraiWindow {
    fn member_changes(&self, team: &Team) -> Vec<MemberChanges> {
        let hub = self.hub.read();
        team.active_members()
            .filter_map(|member| {
                let thread = hub.thread(&member.thread_id)?;
                let files: Vec<(String, usize, usize)> = thread.changes.iter().map(|change| (change.path.clone(), change.added, change.removed)).collect();
                (!files.is_empty()).then(|| MemberChanges { name: member.name.clone(), hue: member.hue, thread_id: member.thread_id.clone(), cwd: thread.cwd.clone(), files })
            })
            .collect()
    }

    /// Files changed across the team (the "Changes N" count).
    pub(super) fn room_changed_file_count(&self, team: &Team) -> usize {
        let hub = self.hub.read();
        let mut paths: Vec<String> = team.active_members().filter_map(|member| hub.thread(&member.thread_id)).flat_map(|thread| thread.changes.iter().map(|change| change.path.to_lowercase())).collect();
        paths.sort_unstable();
        paths.dedup();
        paths.len()
    }

    pub(super) fn render_changes_tab(&self, team: &Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let groups = self.member_changes(team);
        let mut column = room_column().gap(px(18.));
        if groups.is_empty() {
            column = column.child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).text_color(theme.muted_foreground).child("No file changes yet."));
        }
        for group in groups {
            let (added, removed) = group.files.iter().fold((0, 0), |(added, removed), (_, plus, minus)| (added + plus, removed + minus));
            let count = group.files.len();
            let head = h_flex()
                .w_full()
                .gap(px(8.))
                .items_center()
                .child(avatar(&group.name, group.hue, px(24.), cx))
                .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(member_colors(group.hue, cx).name).child(group.name.clone()))
                .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(if count == 1 { "1 file".to_string() } else { format!("{count} files") }))
                .child(div().flex_1())
                .child(plus_minus(added, removed, cx));
            let rows: Vec<AnyElement> = group
                .files
                .iter()
                .enumerate()
                .map(|(index, (path, plus, minus))| {
                    let target = (group.thread_id.clone(), path.clone());
                    let selected = self.team_ui.diff.as_ref() == Some(&target);
                    h_flex()
                        .id(SharedString::from(format!("team-tab-change-{}-{index}", group.name)))
                        .w_full()
                        .px(px(6.))
                        .py(px(5.))
                        .gap(px(8.))
                        .items_center()
                        .rounded(ui::kit::tokens::radius_md())
                        .cursor_pointer()
                        .when(selected, |row| row.bg(tones.track))
                        .hover(|style| style.bg(tones.card))
                        .child(div().flex_1().min_w_0().truncate().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Small.size(cx)).child(hub::relative_path(path, &group.cwd)))
                        .child(plus_minus(*plus, *minus, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.team_ui.diff = Some(target.clone());
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            column = column.child(v_flex().w_full().gap(px(6.)).child(head).child(div().pl(px(11.)).child(tree_line(rows, cx))));
        }
        div().id("team-changes").size_full().overflow_y_scrollbar().child(column)
    }
}
