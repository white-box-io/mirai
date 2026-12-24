//! The Changes tab, laid out like Zed's git panel: a "N Changes · Stage All" bar, Tracked and Untracked
//! sections as folder trees with the stage checkbox on the right, then the branch bar and the commit box.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use std::ops::Range;

use crate::GitPanel;
use crate::change_tree::{ChangeRow, Section};
use crate::git_cli::{ChangedFile, LineCounts};
use crate::status_style::{status_icon, status_style};

const INDENT: f32 = 16.;
const ROW_PADDING: f32 = 8.;
/// Puts the indent guide under the middle of the parent's icon.
const GUIDE_OFFSET: f32 = 7.;

pub fn split_path(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some((folder, name)) => (name, folder),
        None => (path, ""),
    }
}

pub fn line_counts_label(counts: LineCounts, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    h_flex()
        .flex_none()
        .gap_1()
        .text_xs()
        .child(div().text_color(theme.success).child(format!("+{}", counts.added)))
        .child(div().text_color(theme.danger).child(format!("\u{2212}{}", counts.removed)))
}

fn row_left_padding(depth: usize) -> Pixels {
    px(ROW_PADDING + depth as f32 * INDENT)
}

/// One faint vertical line per tree level, like Zed's indent guides.
fn indent_guides(depth: usize, color: Hsla) -> Vec<AnyElement> {
    (0..depth).map(|level| div().absolute().top_0().bottom_0().left(px(ROW_PADDING + level as f32 * INDENT + GUIDE_OFFSET)).w(px(1.)).bg(color).into_any_element()).collect()
}

impl GitPanel {
    pub(crate) fn render_changes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let file_count = self.snapshot.as_ref().map_or(0, |snapshot| snapshot.status.files.len());
        let body = if file_count == 0 { self.render_clean_state(cx).into_any_element() } else { self.render_file_list(file_count, cx).into_any_element() };
        let banners = self.render_banners(cx);
        v_flex().size_full().children(banners).child(div().flex_1().min_h_0().child(body)).child(self.render_top_bar(cx)).child(self.render_commit_box(cx))
    }

    fn render_clean_state(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(ui::mirai_icon("check-circle").size_8().text_color(theme.success.opacity(0.7)))
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("No local changes"))
            .child(div().text_xs().text_color(theme.muted_foreground).child("Edit a file and it shows up here."))
    }

    fn render_file_list(&self, file_count: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let row_count = self.change_rows.len();
        let list = uniform_list("git-files", row_count, cx.processor(|this, range: Range<usize>, _, cx| this.render_change_rows(range, cx))).track_scroll(&self.files_scroll).size_full();
        v_flex().size_full().child(self.render_changes_bar(file_count, cx)).child(div().relative().flex_1().min_h_0().child(list).vertical_scrollbar(&self.files_scroll))
    }

    fn render_changes_bar(&self, file_count: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        // Some entries (nested repositories) never stage, so "everything staged" may never be true: any staged file offers Unstage All.
        let all_staged = self.staged_count > 0;
        let label = format!("{file_count} Change{}", if file_count == 1 { "" } else { "s" });
        h_flex()
            .h(theme::sizes::ROW_HEIGHT)
            .flex_none()
            .pl(px(ROW_PADDING))
            .pr_1()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(theme.sidebar_border)
            .child(div().flex_1().text_xs().text_color(theme.muted_foreground).child(label))
            .child(
                Button::new("git-stage-all")
                    .ghost()
                    .xsmall()
                    .h(px(22.))
                    .px_2()
                    .label(if all_staged { "Unstage all" } else { "Stage all" })
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle_all(!all_staged, window, cx))),
            )
    }

    fn render_change_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        range.filter_map(|index| self.change_rows.get(index).map(|row| self.render_change_row(index, row, cx))).collect()
    }

    fn render_change_row(&self, index: usize, row: &ChangeRow, cx: &mut Context<Self>) -> AnyElement {
        match row {
            ChangeRow::Header { section, count } => self.render_section_header(index, *section, *count, cx).into_any_element(),
            ChangeRow::Folder { label, depth, .. } => render_folder_row(label, *depth, cx).into_any_element(),
            ChangeRow::File { index: file_index, depth } => {
                let file = self.snapshot.as_ref().and_then(|snapshot| snapshot.status.files.get(*file_index));
                match file {
                    Some(file) => self.render_file_row(index, file, *depth, cx).into_any_element(),
                    None => div().into_any_element(),
                }
            }
        }
    }

    fn render_section_header(&self, index: usize, section: Section, count: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let collapsed = self.collapsed_sections.contains(&section);
        let staged = self.section_staged_count(section);
        let panel = cx.entity();
        h_flex()
            .id(("git-section", index))
            .h(theme::sizes::ROW_HEIGHT)
            .w_full()
            .pl(px(ROW_PADDING))
            .pr_2()
            .gap_1()
            .items_center()
            .cursor_pointer()
            .hover(|style| style.bg(theme.foreground.opacity(0.06)))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_section_collapsed(section, cx)))
            .child(ui::mirai_icon(if collapsed { "chevron-right" } else { "chevron-down" }).xsmall().text_color(theme.muted_foreground))
            .child(div().flex_1().text_xs().text_color(theme.muted_foreground).child(section.title()))
            .child(div().px_1().rounded(ui::kit::tokens::radius_md()).bg(theme.muted).text_xs().text_color(theme.muted_foreground).child(count.to_string()))
            .child(
                Checkbox::new(("git-section-check", index))
                    .checked(staged == count)
                    .indeterminate(staged > 0 && staged < count)
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        panel.update(cx, |this, cx| this.toggle_section(section, staged == 0, window, cx));
                    }),
            )
    }

    fn render_file_row(&self, index: usize, file: &ChangedFile, depth: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let style = status_style(file, cx);
        let counts = self.snapshot.as_ref().and_then(|snapshot| snapshot.counts.get(&file.path).copied());
        let selected = self.selected_path.as_deref() == Some(file.path.as_str());
        let name = split_path(&file.path).0.to_string();
        let partly_staged = file.is_staged() && file.unstaged.is_some();
        let panel = cx.entity();
        let meaning = style.meaning;
        let (for_menu, for_check, for_open) = (file.clone(), file.clone(), file.clone());
        h_flex()
            .id(("git-file-row", index))
            .relative()
            .h(theme::sizes::ROW_HEIGHT)
            .w_full()
            .pl(row_left_padding(depth))
            .pr_2()
            .gap_1p5()
            .items_center()
            .cursor_pointer()
            .children(indent_guides(depth, theme.border.opacity(0.6)))
            .when(selected, |row| row.bg(theme.primary.opacity(0.18)))
            .when(!selected, |row| row.hover(|style| style.bg(theme.foreground.opacity(0.06))))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(meaning).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.show_working_diff(for_open.clone(), cx)))
            .child(status_icon(&style))
            .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
            .when_some(counts, |row, counts| row.child(line_counts_label(counts, cx)))
            .child(
                Checkbox::new(("git-file-check", index))
                    .checked(file.is_staged())
                    .indeterminate(partly_staged)
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        panel.update(cx, |this, cx| this.toggle_file(&for_check, window, cx));
                    }),
            )
            .context_menu({
                let panel = cx.entity();
                move |popup, _, _| file_menu(popup, &panel, &for_menu)
            })
    }

    fn render_commit_box(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let staged = self.staged_count;
        let summary_empty = self.summary.read(cx).value().trim().is_empty();
        let label = if staged == 0 { "Commit".to_string() } else { format!("Commit {staged}") };
        v_flex()
            .flex_none()
            .p_2()
            .gap_1p5()
            .border_t_1()
            .border_color(theme.sidebar_border)
            .child(Input::new(&self.summary))
            .child(Textarea::new(&self.description))
            .child(
                h_flex().gap_2().items_center().child(div().flex_1()).child(
                    Button::new("git-commit")
                        .primary()
                        .label(label)
                        .tooltip("Commit the ticked files")
                        .disabled(staged == 0 || summary_empty || self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
                ),
            )
            .when_some(self.last_commit_summary.clone(), |column, summary| column.child(self.render_undo_row(summary, cx)))
    }

    fn render_undo_row(&self, summary: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        h_flex()
            .gap_2()
            .items_center()
            .child(ui::mirai_icon("commit").small().text_color(theme.success))
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(summary))
            .child(
                Button::new("git-undo-commit")
                    .ghost()
                    .xsmall()
                    .icon(ui::mirai_icon("undo"))
                    .tooltip("Undo the last commit")
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_undo_commit(window, cx))),
            )
    }
}

fn render_folder_row(label: &str, depth: usize, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .relative()
        .h(theme::sizes::ROW_HEIGHT)
        .w_full()
        .pl(row_left_padding(depth))
        .pr_2()
        .gap_1p5()
        .items_center()
        .children(indent_guides(depth, theme.border.opacity(0.6)))
        .child(ui::mirai_icon("folder-open").small().text_color(theme.muted_foreground))
        .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme.muted_foreground).child(label.to_string()))
}

fn file_menu(popup: gpui_kit::component::menu::PopupMenu, panel: &Entity<GitPanel>, file: &ChangedFile) -> gpui_kit::component::menu::PopupMenu {
    let discard = {
        let (panel, file) = (panel.clone(), file.clone());
        PopupMenuItem::new("Discard changes\u{2026}").on_click(move |_, window, cx| panel.update(cx, |panel, cx| panel.confirm_discard(file.clone(), window, cx)))
    };
    let open = {
        let (panel, file) = (panel.clone(), file.clone());
        PopupMenuItem::new("Open file").on_click(move |_, _, cx| panel.update(cx, |panel, cx| panel.open_file(&file, cx)))
    };
    let copy = {
        let (panel, file) = (panel.clone(), file.clone());
        PopupMenuItem::new("Copy path").on_click(move |_, _, cx| panel.update(cx, |panel, cx| panel.copy_path(&file, cx)))
    };
    popup.item(discard).separator().item(open).item(copy)
}
