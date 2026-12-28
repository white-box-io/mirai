//! The Branch tab: everything this branch changed since it left its base (commits and files, committed or not),
//! one file's diff on click, and "Review all" for every file in one diff tab.

use git_core::branch::{BranchCommit, BranchFile};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::side_by_side::{Line, RowKind, SideRow};
use ui::kit::shell::icon_button::small_icon_button;

use crate::changes_view::{line_counts_label, split_path};
use crate::git_cli::LineCounts;
use crate::panel_pieces::{CONTROL_HEIGHT, ROW_HEIGHT, group_label, list_row, loading_note, meta_text, state_note};
use crate::{GitPanel, GitPanelEvent};

/// "Review all" puts at most this many files in one tab, so a huge branch stays quick to open.
const REVIEW_ALL_LIMIT: usize = 80;

/// What the Branch tab shows, read in the background.
#[derive(Default)]
pub(crate) struct BranchReview {
    /// The base the user picked; None uses `git_core::branch::default_base`.
    pub chosen_base: Option<String>,
    /// The base the last read compared with.
    pub base: String,
    pub files: Vec<BranchFile>,
    pub commits: Vec<BranchCommit>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
}

struct BranchRead {
    base: String,
    files: Result<Vec<BranchFile>, String>,
    commits: Vec<BranchCommit>,
}

fn read_branch(top: &std::path::Path, chosen: Option<String>) -> BranchRead {
    let base = chosen.unwrap_or_else(|| git_core::branch::default_base(top));
    let files = git_core::branch::branch_files(top, &base);
    let commits = git_core::branch::branch_commits(top, &base).unwrap_or_default();
    BranchRead { base, files, commits }
}

/// A row that names the next file in "Review all".
fn file_heading_row(file: &BranchFile) -> SideRow {
    let text = format!("\u{2500}\u{2500} {}  (+{} \u{2212}{})", file.path, file.added, file.removed);
    let line = Line { number: 0, text };
    SideRow { left: Some(line.clone()), right: Some(line), kind: RowKind::Same, left_parts: Vec::new(), right_parts: Vec::new() }
}

fn status_color(status: char, cx: &App) -> Hsla {
    let palette = theme::palette(cx);
    match status {
        'A' => palette.green,
        'D' => palette.red,
        _ => palette.amber,
    }
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

impl GitPanel {
    /// Reads the branch's changes again (on opening the tab, a new base, a refresh, or a changed status).
    pub(crate) fn load_branch_review(&mut self, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        if self.branch.loading {
            return;
        }
        self.branch.loading = true;
        let chosen = self.branch.chosen_base.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async move { read_branch(&top, chosen) }).await;
            let _ = this.update(cx, |panel, cx| {
                let review = &mut panel.branch;
                review.loading = false;
                review.loaded = true;
                review.base = read.base;
                review.commits = read.commits;
                match read.files {
                    Ok(files) => {
                        review.files = files;
                        review.error = None;
                    }
                    Err(error) => {
                        review.files.clear();
                        review.error = Some(error.lines().next().unwrap_or("git could not compare the branch").to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_branch_base(&mut self, base: Option<String>, cx: &mut Context<Self>) {
        self.branch.chosen_base = base;
        self.load_branch_review(cx);
    }

    fn show_branch_file(&mut self, file: BranchFile, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        let base = self.branch.base.clone();
        let title = format!("{}  vs {base}", file.path);
        self.emit_branch_diff(title, move || {
            let (old, new) = git_core::branch::branch_file_texts(&top, &base, &file.path).unwrap_or_default();
            office::side_by_side::align_lines(&old, &new)
        }, cx);
    }

    fn review_all(&mut self, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        let base = self.branch.base.clone();
        let files: Vec<BranchFile> = self.branch.files.iter().take(REVIEW_ALL_LIMIT).cloned().collect();
        let title = format!("All changes vs {base}");
        self.emit_branch_diff(title, move || {
            let mut rows = Vec::new();
            for file in &files {
                rows.push(file_heading_row(file));
                let (old, new) = git_core::branch::branch_file_texts(&top, &base, &file.path).unwrap_or_default();
                rows.extend(office::side_by_side::align_lines(&old, &new));
            }
            rows
        }, cx);
    }

    fn emit_branch_diff(&mut self, title: String, work: impl FnOnce() -> Vec<SideRow> + Send + 'static, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let rows = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update(cx, |_, cx| cx.emit(GitPanelEvent::ShowDiff { title, rows }));
        })
        .detach();
    }

    pub(crate) fn render_branch(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let review = &self.branch;
        let body: AnyElement = if !review.loaded {
            loading_note("Comparing the branch…", cx).into_any_element()
        } else if let Some(error) = review.error.clone() {
            let retry = self.branch_reload_button("git-branch-retry", "Retry", cx);
            state_note("warning", error, Some(retry), cx).into_any_element()
        } else if review.files.is_empty() && review.commits.is_empty() {
            let line = format!("Nothing changed since {}", review.base);
            let refresh = self.branch_reload_button("git-branch-empty-refresh", "Refresh", cx);
            state_note("branch", line, Some(refresh), cx).into_any_element()
        } else {
            v_flex()
                .id("git-branch-review")
                .size_full()
                .px(px(6.))
                .overflow_y_scroll()
                .child(group_label(plural(review.commits.len(), "commit"), cx))
                .children(review.commits.iter().enumerate().map(|(index, commit)| commit_row(index, commit, cx).into_any_element()))
                .child(group_label(plural(review.files.len(), "changed file"), cx))
                .children(review.files.iter().enumerate().map(|(index, file)| self.branch_file_row(index, file, cx).into_any_element()))
                .into_any_element()
        };
        v_flex().size_full().child(self.render_branch_header(cx)).child(div().flex_1().min_h_0().child(body))
    }

    fn branch_reload_button(&self, id: &'static str, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        Button::new(id).outline().h(CONTROL_HEIGHT).label(label).on_click(cx.listener(|this, _, _, cx| this.load_branch_review(cx))).into_any_element()
    }

    fn render_branch_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let review = &self.branch;
        let base_label = if review.base.is_empty() { "…".to_string() } else { review.base.clone() };
        let branches: Vec<String> = self.snapshot.as_ref().map(|snapshot| snapshot.branches.iter().filter(|branch| !branch.current).map(|branch| branch.name.clone()).collect()).unwrap_or_default();
        let chosen = review.chosen_base.clone();
        let panel = cx.entity();
        h_flex()
            .flex_none()
            .h(px(36.))
            .px_2()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(div().flex_none().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_muted).child("Compared with"))
            .child(
                Button::new("git-branch-base")
                    .ghost()
                    .h(CONTROL_HEIGHT)
                    .label(base_label)
                    .dropdown_caret(true)
                    .tooltip("The branch these changes are compared with")
                    .dropdown_menu(move |menu, _, _| base_menu(menu, &branches, chosen.as_deref(), &panel)),
            )
            .child(div().flex_1())
            .when(review.loading, |row| row.child(ui::spinner(palette.text_muted)))
            .child(
                small_icon_button("git-branch-refresh", "refresh", cx)
                    .tooltip("Read the branch again")
                    .disabled(review.loading)
                    .on_click(cx.listener(|this, _, _, cx| this.load_branch_review(cx))),
            )
            .child(
                Button::new("git-branch-review-all")
                    .ghost()
                    .h(CONTROL_HEIGHT)
                    .label("Review all")
                    .tooltip("Every changed file in one diff tab")
                    .disabled(review.files.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.review_all(cx))),
            )
    }

    fn branch_file_row(&self, index: usize, file: &BranchFile, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = theme::palette(cx).text_muted;
        let (name, folder) = split_path(&file.path);
        let color = status_color(file.status, cx);
        let chosen = file.clone();
        let folder = match &file.old_path {
            Some(old) => format!("{folder}  (was {old})"),
            None => folder.to_string(),
        };
        list_row(("git-branch-file", index), false, cx)
            .child(div().w(px(12.)).flex_none().font_family(theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(color).child(file.status.to_string()))
            .child(div().flex_none().max_w_3_5().truncate().child(name.to_string()))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(folder))
            .child(line_counts_label(LineCounts { added: file.added, removed: file.removed }, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.show_branch_file(chosen.clone(), cx)))
    }
}

fn commit_row(index: usize, commit: &BranchCommit, cx: &App) -> impl IntoElement + use<> {
    let palette = theme::palette(cx);
    h_flex()
        .id(("git-branch-commit", index))
        .h(ROW_HEIGHT)
        .w_full()
        .flex_none()
        .px_2()
        .gap_2()
        .items_center()
        .child(ui::mirai_icon("commit").small().text_color(palette.text_muted))
        .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).child(commit.subject.clone()))
        .child(meta_text(commit.short_hash.clone(), cx))
}

fn base_menu(menu: PopupMenu, branches: &[String], chosen: Option<&str>, panel: &Entity<GitPanel>) -> PopupMenu {
    let auto_panel = panel.clone();
    let mut menu = menu
        .label("Compare with")
        .item(PopupMenuItem::new("Where this branch started (auto)").checked(chosen.is_none()).on_click(move |_, _, cx| auto_panel.update(cx, |panel, cx| panel.set_branch_base(None, cx))));
    for name in branches {
        let (panel, base) = (panel.clone(), name.clone());
        menu = menu.item(PopupMenuItem::new(name.clone()).checked(chosen == Some(name.as_str())).on_click(move |_, _, cx| panel.update(cx, |panel, cx| panel.set_branch_base(Some(base.clone()), cx))));
    }
    ui::picker_menu(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn heading_row_names_the_file_and_counts() {
        let file = BranchFile { path: "src/a.rs".into(), old_path: None, status: 'M', added: 3, removed: 1 };
        let row = file_heading_row(&file);
        assert!(row.left.unwrap().text.contains("src/a.rs  (+3 \u{2212}1)"));
        assert_eq!(plural(1, "commit"), "1 commit");
        assert_eq!(plural(2, "commit"), "2 commits");
    }
}
