//! The Problems panel under the editor (Ctrl+Shift+M): language server errors and warnings of every open file, grouped by file.

use editor_pane::{FileProblems, Problem, ProblemSeverity};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::resizable::{ResizableState, resizable_panel, v_resizable};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::MiraiWindow;
use crate::keymap::ToggleProblems;

const DEFAULT_HEIGHT: Pixels = px(220.);
const HEIGHT_RANGE: std::ops::Range<Pixels> = px(120.)..px(900.);

fn display_path(path: &Path, root: &str) -> String {
    let shown = path.strip_prefix(root).unwrap_or(path);
    shown.to_string_lossy().replace('\\', "/")
}

fn split_file_and_dir(shown_path: &str) -> (&str, &str) {
    match shown_path.rsplit_once('/') {
        Some((dir, name)) => (name, dir),
        None => (shown_path, ""),
    }
}

fn toggle_membership(set: &mut HashSet<PathBuf>, path: &Path) {
    if !set.remove(path) {
        set.insert(path.to_path_buf());
    }
}

fn counted(count: usize, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

fn summary(errors: usize, warnings: usize, notes: usize) -> String {
    let parts: Vec<String> = [(errors, "error"), (warnings, "warning"), (notes, "note")].into_iter().filter(|(count, _)| *count > 0).map(|(count, noun)| counted(count, noun)).collect();
    if parts.is_empty() { "No problems".to_string() } else { parts.join(", ") }
}

impl MiraiWindow {
    pub(crate) fn on_toggle_problems(&mut self, _: &ToggleProblems, _: &mut Window, cx: &mut Context<Self>) {
        self.set_problems_open(!self.show_problems, cx);
    }

    pub(crate) fn set_problems_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.show_problems = open;
        self.save_layout_now();
        cx.notify();
    }

    fn remember_problems_height(&mut self, state: &Entity<ResizableState>, cx: &mut Context<Self>) {
        let Some(height) = state.read(cx).sizes().get(1).map(|size| f32::from(*size)) else { return };
        self.problems_height = height;
        self.layout_unsaved = true;
        self.schedule_layout_save(cx);
    }

    /// The editor area with the Problems panel under it when it is open.
    pub(crate) fn with_problems_panel(&mut self, above: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_problems {
            return above;
        }
        let height = if self.problems_height > 0.0 { px(self.problems_height) } else { DEFAULT_HEIGHT };
        v_resizable("mirai-problems-layout")
            .on_resize(cx.listener(|this, state: &Entity<ResizableState>, _, cx| this.remember_problems_height(state, cx)))
            .child(resizable_panel().child(above))
            .child(resizable_panel().size(height).size_range(HEIGHT_RANGE).child(self.render_problems_panel(cx)))
            .into_any_element()
    }

    fn render_problems_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (errors, warnings) = self.editor_pane.read(cx).problem_counts();
        let files = self.editor_pane.read(cx).problems();
        let all_items: usize = files.iter().map(|file| file.problems.len()).sum();
        let notes = all_items.saturating_sub(errors + warnings);
        let body = if files.is_empty() {
            ui::muted_row("No problems in the open files", cx).into_any_element()
        } else {
            let rows: Vec<AnyElement> = files.iter().enumerate().map(|(index, file)| self.render_file_problems(index, file, cx).into_any_element()).collect();
            v_flex().w_full().children(rows).into_any_element()
        };
        v_flex()
            .size_full()
            .bg(theme.background)
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .h(theme::sizes::PANEL_HEADER_HEIGHT)
                    .flex_none()
                    .px_3()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_sm()
                    .child(div().font_weight(FontWeight::MEDIUM).child("Problems"))
                    .child(div().text_color(theme.muted_foreground).child(summary(errors, warnings, notes)))
                    .child(div().flex_1())
                    .child(
                        Button::new("problems-close")
                            .ghost()
                            .with_size(ui::ICON_BUTTON)
                            .icon(ui::mirai_icon("close"))
                            .tooltip_with_action("Close", &ToggleProblems, Some(crate::keymap::KEY_CONTEXT))
                            .on_click(cx.listener(|this, _, _, cx| this.set_problems_open(false, cx))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("problems-scroll").size_full().overflow_y_scroll().track_scroll(&self.problems_scroll).child(body))
                    .vertical_scrollbar(&self.problems_scroll),
            )
    }

    fn render_file_problems(&self, file_index: usize, file: &FileProblems, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let collapsed = self.collapsed_problem_files.contains(&file.path);
        let rows: Vec<AnyElement> = if collapsed {
            Vec::new()
        } else {
            file.problems.iter().enumerate().map(|(index, problem)| self.render_problem(file_index, index, &file.path, problem, cx).into_any_element()).collect()
        };
        let shown_path = display_path(&file.path, &self.project_root);
        let (name, dir) = split_file_and_dir(&shown_path);
        let (name, dir) = (name.to_string(), dir.to_string());
        let chevron = ui::mirai_icon(if collapsed { "chevron-right" } else { "chevron-down" });
        let path = file.path.clone();
        v_flex()
            .child(
                h_flex()
                    .id(SharedString::from(format!("problem-file-{file_index}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .px_3()
                    .gap_2()
                    .items_center()
                    .text_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.list_hover))
                    .child(chevron.small().text_color(theme.muted_foreground))
                    .child(ui::mirai_icon("file").small().text_color(theme.muted_foreground))
                    .child(div().flex_none().child(name))
                    .child(div().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(dir))
                    .child(div().text_xs().text_color(theme.muted_foreground).child(file.problems.len().to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        toggle_membership(&mut this.collapsed_problem_files, &path);
                        cx.notify();
                    })),
            )
            .children(rows)
    }

    fn render_problem(&self, file_index: usize, index: usize, path: &Path, problem: &Problem, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (icon, color) = match problem.severity {
            ProblemSeverity::Error => (ui::mirai_icon("x-circle"), theme.danger),
            ProblemSeverity::Warning => (ui::mirai_icon("warning"), theme.warning),
            ProblemSeverity::Info => (ui::mirai_icon("info"), theme.muted_foreground),
        };
        let (path, line) = (path.to_path_buf(), problem.line + 1);
        h_flex()
            .id(SharedString::from(format!("problem-{file_index}-{index}")))
            .h(theme::sizes::ROW_HEIGHT)
            .pl_8()
            .pr_3()
            .gap_2()
            .items_center()
            .text_sm()
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .child(Icon::new(icon).small().text_color(color))
            .child(div().flex_1().min_w_0().truncate().child(problem.message.clone()))
            .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(format!("Ln {}, Col {}", line, problem.column + 1)))
            .on_click(cx.listener(move |this, _, window, cx| this.open_file_at(path.clone(), Some(line), window, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn summary_names_each_kind() {
        assert_eq!(summary(0, 0, 0), "No problems");
        assert_eq!(summary(2, 0, 0), "2 errors");
        assert_eq!(summary(0, 1, 0), "1 warning");
        assert_eq!(summary(3, 4, 0), "3 errors, 4 warnings");
        assert_eq!(summary(0, 0, 2), "2 notes");
    }

    #[::core::prelude::v1::test]
    fn file_and_dir_split() {
        assert_eq!(split_file_and_dir("src/a.rs"), ("a.rs", "src"));
        assert_eq!(split_file_and_dir("a.rs"), ("a.rs", ""));
    }

    #[::core::prelude::v1::test]
    fn collapse_toggles() {
        let mut set = HashSet::new();
        toggle_membership(&mut set, Path::new("a.rs"));
        assert!(set.contains(Path::new("a.rs")));
        toggle_membership(&mut set, Path::new("a.rs"));
        assert!(set.is_empty());
    }

    #[::core::prelude::v1::test]
    fn paths_show_relative_to_the_project() {
        assert_eq!(display_path(Path::new("F:/p/src/a.rs"), "F:/p"), "src/a.rs");
        assert_eq!(display_path(Path::new("G:/other/a.rs"), "F:/p"), "G:/other/a.rs");
    }
}
