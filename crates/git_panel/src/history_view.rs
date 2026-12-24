//! The History tab: commit list and the files of the chosen commit.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use std::ops::Range;

use crate::changes_view::{line_counts_label, split_path};
use crate::commit_card_resize::{card_height, history_probe};
use crate::git_cli::Commit;
use crate::GitPanel;

const COMMIT_ROW_HEIGHT: Pixels = px(44.);

impl GitPanel {
    pub(crate) fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let file_history = self.file_history.is_some();
        if !self.history_loaded && !file_history {
            return loading_state("Loading history…", cx).into_any_element();
        }
        if self.listed_commits().is_empty() && !self.file_history.as_ref().is_some_and(|history| history.loading) {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(ui::mirai_icon("commit").size_8().text_color(theme.muted_foreground))
                .child(div().text_sm().child(if file_history { "No commits changed this file" } else { "No commits yet" }))
                .children(self.render_file_history_header(cx))
                .into_any_element();
        }
        let list = uniform_list("git-commits", self.listed_commits().len(), cx.processor(|this, range: Range<usize>, _, cx| this.render_commit_rows(range, cx))).track_scroll(&self.history_scroll).size_full();
        v_flex()
            .id("git-history")
            .relative()
            .size_full()
            .child(history_probe())
            .children(self.render_file_history_header(cx))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.drag_card_height(event.position.y, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.stop_card_drag()))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.stop_card_drag()))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .vertical_scrollbar(&self.history_scroll),
            )
            .when_some(self.selected_commit.clone(), |column, commit| column.child(self.render_commit_detail(commit, cx)))
            .into_any_element()
    }

    fn render_commit_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let start = range.start;
        let visible = self.listed_commits().get(range).unwrap_or_default();
        visible.iter().enumerate().map(|(offset, commit)| self.render_commit_row(start + offset, commit, cx).into_any_element()).collect()
    }

    fn render_commit_row(&self, index: usize, commit: &Commit, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let selected = self.selected_commit.as_ref().is_some_and(|selected| selected.hash == commit.hash);
        let chosen = commit.clone();
        let picked = commit.clone();
        let panel = cx.entity();
        h_flex()
            .id(("git-commit-row", index))
            .h(COMMIT_ROW_HEIGHT)
            .w_full()
            .flex_none()
            .px_2()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .border_l_2()
            .when(selected, |row| row.bg(theme.primary.opacity(0.22)).border_color(theme.primary))
            .when(!selected, |row| row.border_color(theme.transparent).hover(|style| style.bg(theme.foreground.opacity(0.08))))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(commit.summary.clone()))
                    .child(div().truncate().text_xs().text_color(theme.muted_foreground).child(format!("{} \u{b7} {}", commit.author, commit.age))),
            )
            .child(hash_chip(&commit.short_hash, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.open_listed_commit(chosen.clone(), cx)))
            .context_menu(move |menu, _, _| {
                let (panel, commit) = (panel.clone(), picked.clone());
                menu.item(PopupMenuItem::new("Cherry-pick onto current branch").on_click(move |_, window, cx| panel.update(cx, |panel, cx| panel.cherry_pick(commit.clone(), window, cx))))
            })
    }

    fn render_commit_detail(&self, commit: Commit, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let rows: Vec<AnyElement> = self
            .commit_files
            .iter()
            .enumerate()
            .map(|(index, (path, counts))| {
                let (name, folder) = split_path(path);
                let (chosen, path_for_click) = (commit.clone(), path.clone());
                h_flex()
                    .id(("git-commit-file", index))
                    .h(theme::sizes::ROW_HEIGHT)
                    .w_full()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.foreground.opacity(0.08)))
                    .child(ui::mirai_icon("diff").small().text_color(theme.info))
                    .child(div().flex_none().max_w_3_5().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(name.to_string()))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(folder.to_string()))
                    .child(line_counts_label(*counts, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_commit_diff(chosen.clone(), path_for_click.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .flex_none()
            .h(card_height())
            .child(self.render_card_handle(cx))
            .child(
                h_flex()
                    .h(theme::sizes::ROW_HEIGHT)
                    .px_2()
                    .gap_2()
                    .items_center()
                    .child(hash_chip(&commit.short_hash, cx))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(if self.commit_files_loading {
                        "Loading files…".to_string()
                    } else {
                        format!("{} changed file{}", self.commit_files.len(), if self.commit_files.len() == 1 { "" } else { "s" })
                    }))
                    .child(Button::new("git-commit-close").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("close")).tooltip("Close").on_click(cx.listener(|this, _, _, cx| this.close_commit(cx)))),
            )
            .when(self.commit_files_loading, |card| card.child(loading_state("Loading changed files…", cx)))
            .when(!self.commit_files_loading, |card| card.child(v_flex().id("git-commit-files").flex_1().min_h_0().overflow_y_scroll().children(rows)))
    }
}

fn loading_state(label: &'static str, cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .child(ui::spinner(muted))
        .child(div().text_xs().text_color(muted).child(label))
}

fn hash_chip(short_hash: &str, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    div().flex_none().px_1p5().py_0p5().rounded(ui::kit::scale::radius_none()).bg(theme.secondary).text_xs().font_family(theme::CODE_FONT).text_color(theme.muted_foreground).child(short_hash.to_string())
}
