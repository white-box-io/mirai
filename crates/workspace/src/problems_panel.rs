//! The Problems view of the side bar (Ctrl+Shift+M): language server errors and warnings of every open file, grouped by file.

use editor_pane::{FileProblems, Problem, ProblemSeverity};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::MiraiWindow;
use crate::drawer::{list_row, meta_text, side_header, state_note};
use crate::keymap::ToggleProblems;
use crate::settings_kit::{CONTROL_HEIGHT, segment, segment_track};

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

/// The project checks' rows as per-file problems, in the order given (lines and columns become 0-based).
/// The check's name follows the message, so the source of each row stays visible.
fn project_files_from(rows: &[office::check_problems::ProjectProblem], root: &str) -> Vec<FileProblems> {
    use office::check_problems::ProblemLevel;
    let mut files: Vec<FileProblems> = Vec::new();
    for row in rows {
        let path = Path::new(root).join(&row.path);
        let problem = Problem {
            line: row.line.saturating_sub(1),
            column: row.column.saturating_sub(1),
            severity: match row.severity {
                ProblemLevel::Error => ProblemSeverity::Error,
                ProblemLevel::Warning => ProblemSeverity::Warning,
                ProblemLevel::Info => ProblemSeverity::Info,
            },
            message: if row.check.is_empty() { row.message.clone() } else { format!("{} · {}", row.message, row.check) },
        };
        match files.last_mut() {
            Some(file) if file.path == path => file.problems.push(problem),
            _ => files.push(FileProblems { path, problems: vec![problem] }),
        }
    }
    files
}

/// Right click on a problem: ask about it, fix it, copy it, or go to it.
fn problem_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, path: &Path, problem: &Problem) -> PopupMenu {
    let line = problem.line + 1;
    let (ask_view, fix_view, go_view) = (view.clone(), view.clone(), view.clone());
    let (ask_path, fix_path, go_path) = (path.to_path_buf(), path.to_path_buf(), path.to_path_buf());
    let (ask_problem, fix_problem) = (problem.clone(), problem.clone());
    let message = problem.message.clone();
    menu.item(PopupMenuItem::new("Ask about this").on_click(move |_, window, cx| ask_view.update(cx, |this, cx| this.ask_about_problem(&ask_path, &ask_problem, window, cx))))
        .item(PopupMenuItem::new("Fix").on_click(move |_, window, cx| fix_view.update(cx, |this, cx| this.fix_problem(&fix_path, &fix_problem, window, cx))))
        .separator()
        .item(PopupMenuItem::new("Copy message").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(message.clone()))))
        .item(PopupMenuItem::new(format!("Go to line {line}")).on_click(move |_, window, cx| go_view.update(cx, |this, cx| this.open_file_at(go_path.clone(), Some(line), window, cx))))
}

fn counts(files: &[FileProblems]) -> (usize, usize) {
    let count = |severity: ProblemSeverity| files.iter().flat_map(|file| &file.problems).filter(|problem| problem.severity == severity).count();
    (count(ProblemSeverity::Error), count(ProblemSeverity::Warning))
}

fn summary(errors: usize, warnings: usize, notes: usize) -> String {
    let parts: Vec<String> = [(errors, "error"), (warnings, "warning"), (notes, "note")].into_iter().filter(|(count, _)| *count > 0).map(|(count, noun)| counted(count, noun)).collect();
    if parts.is_empty() { "No problems".to_string() } else { parts.join(", ") }
}

impl MiraiWindow {
    pub(crate) fn on_toggle_problems(&mut self, _: &ToggleProblems, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_side_view(crate::layout_regions::SideView::Problems, cx);
    }

    /// Problems is a side bar view: opening it shows the side bar on Problems;
    /// closing it hides the side bar only while Problems is the view shown.
    pub(crate) fn set_problems_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.show_side_view(crate::layout_regions::SideView::Problems, cx);
        } else if self.side_view_shown(crate::layout_regions::SideView::Problems) {
            self.toggle_side_view(crate::layout_regions::SideView::Problems, cx);
        }
    }

    /// The language servers' problems and the last tasks' problems together, with (errors, warnings).
    pub(crate) fn all_problems(&self, cx: &App) -> (Vec<FileProblems>, usize, usize) {
        let files = crate::task_runs::merged_problems(self.editor_pane.read(cx).problems(), self.task_runs.file_problems());
        let (errors, warnings) = counts(&files);
        (files, errors, warnings)
    }

    /// The whole project's problems from its check commands, with (errors, warnings) and whether checks are running.
    pub(crate) fn project_problems(&self) -> (Vec<FileProblems>, usize, usize, bool) {
        let (rows, running) = self.hub.read().project_problems(&self.project_root);
        let files = project_files_from(&rows, &self.project_root);
        let (errors, warnings) = counts(&files);
        (files, errors, warnings, running)
    }

    /// (errors, warnings) for the scope the Problems view shows, so the status bar agrees with it.
    pub(crate) fn project_scope_counts(&self) -> Option<(usize, usize)> {
        self.problems_project_scope.then(|| {
            let (_, errors, warnings, _) = self.project_problems();
            (errors, warnings)
        })
    }

    fn set_problems_scope(&mut self, project: bool, cx: &mut Context<Self>) {
        if self.problems_project_scope == project { return; }
        self.problems_project_scope = project;
        // The first look at the project runs the checks once, so the list isn't empty for no reason.
        if project && !self.hub.read().project_problems(&self.project_root).1 && self.project_problems().0.is_empty() {
            self.run_project_checks();
        }
        cx.notify();
    }

    fn run_project_checks(&self) {
        let hub = self.hub.clone();
        let project = self.project_root.clone();
        tokio::spawn(async move {
            if let Ok(answer) = hub.call(hub::HubCall::RunProjectChecks { project }).await
                && let Some(error) = answer.get("error").and_then(serde_json::Value::as_str)
            {
                hub.read().notice.replace(format!("Could not run the project checks: {error}"));
            }
        });
    }

    fn render_scope_row(&self, running: bool, cx: &mut Context<Self>) -> AnyElement {
        let project = self.problems_project_scope;
        let muted = ::theme::palette(cx).text_muted;
        let switch = segment_track(cx)
            .child(segment("problems-scope-open", !project, cx).child("Open files").on_click(cx.listener(|this, _, _, cx| this.set_problems_scope(false, cx))))
            .child(segment("problems-scope-project", project, cx).child("Project").on_click(cx.listener(|this, _, _, cx| this.set_problems_scope(true, cx))));
        h_flex()
            .h(px(36.))
            .flex_none()
            .px(px(8.))
            .gap_2()
            .items_center()
            .child(switch)
            .child(div().flex_1())
            .when(project && running, |row| {
                row.child(h_flex().gap_1p5().items_center().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(ui::spinner(muted)).child("Running checks…"))
            })
            .when(project && !running, |row| {
                row.child(Button::new("problems-run-checks").ghost().h(CONTROL_HEIGHT).label("Run checks").on_click(cx.listener(|this, _, _, cx| {
                    this.run_project_checks();
                    cx.notify();
                })))
            })
            .into_any_element()
    }

    fn render_task_output(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let lines = self.task_runs.log_lines();
        if lines.is_empty() {
            return ui::muted_row("The task has no output yet", cx).into_any_element();
        }
        v_flex()
            .w_full()
            .px_3()
            .py_1()
            .font_family(theme.mono_font_family.clone())
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .children(lines.into_iter().map(|line| div().min_h(px(16.)).whitespace_nowrap().child(line)))
            .into_any_element()
    }

    fn render_task_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let Some(state) = self.task_runs.state.clone() else { return div().into_any_element() };
        let color = match &state {
            crate::task_runs::RunState::Finished { code: Some(0), .. } => palette.text_muted,
            crate::task_runs::RunState::Running(_) | crate::task_runs::RunState::Stopped(_) => palette.text_muted,
            _ => palette.red,
        };
        let showing_output = self.task_runs.show_output;
        h_flex()
            .gap_1()
            .items_center()
            .child(div().min_w_0().truncate().text_color(color).child(state.text()))
            .child(
                Button::new("task-output-toggle")
                    .ghost()
                    .small()
                    .label(if showing_output { "Show problems" } else { "Show output" })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_task_output(cx))),
            )
            .when(state.is_running(), |row| {
                row.child(Button::new("task-stop").ghost().small().label("Stop").on_click(cx.listener(|this, _, _, cx| this.stop_task(cx))))
            })
            .into_any_element()
    }

    /// The Problems view of the side bar: every open file's errors and warnings, grouped by file,
    /// with the last task's problems and its output toggle.
    pub(crate) fn render_problems_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let project = self.problems_project_scope;
        let (files, errors, warnings, running) = if project {
            self.project_problems()
        } else {
            let (files, errors, warnings) = self.all_problems(cx);
            (files, errors, warnings, false)
        };
        let all_items: usize = files.iter().map(|file| file.problems.len()).sum();
        let notes = all_items.saturating_sub(errors + warnings);
        let fix_all = (all_items > 0).then(|| {
            let fix_files = files.clone();
            Button::new("problems-fix-all").ghost().small().label("Fix all").on_click(cx.listener(move |this, _, window, cx| this.fix_all_problems(&fix_files, window, cx)))
        });
        let body = if !project && self.task_runs.show_output && self.task_runs.log.is_some() {
            self.render_task_output(cx)
        } else if files.is_empty() {
            let empty = match (project, running) {
                (true, true) => "Running the project's checks…",
                (true, false) => "No problems from the project's checks",
                (false, _) => "No problems in the open files",
            };
            let run_checks = (project && !running).then(|| {
                Button::new("problems-empty-run-checks")
                    .outline()
                    .h(CONTROL_HEIGHT)
                    .label("Run checks")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.run_project_checks();
                        cx.notify();
                    }))
                    .into_any_element()
            });
            state_note("check-circle", empty, run_checks, cx).into_any_element()
        } else {
            let rows: Vec<AnyElement> = files.iter().enumerate().map(|(index, file)| self.render_file_problems(index, file, cx).into_any_element()).collect();
            v_flex().w_full().px(px(6.)).children(rows).into_any_element()
        };
        v_flex()
            .size_full()
            .child(side_header("Problems", cx))
            .child(self.render_scope_row(running, cx))
            .child(
                h_flex()
                    .h(px(28.))
                    .flex_none()
                    .px(px(14.))
                    .gap_2()
                    .items_center()
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .text_color(::theme::palette(cx).text_muted)
                    .child(div().flex_1().child(summary(errors, warnings, notes)))
                    .children(fix_all)
                    .when(!project, |row| row.child(self.render_task_controls(cx))),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("problems-scroll").size_full().overflow_y_scroll().track_scroll(&self.problems_scroll).child(body))
                    .vertical_scrollbar(&self.problems_scroll),
            )
            .into_any_element()
    }

    fn render_file_problems(&self, file_index: usize, file: &FileProblems, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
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
                list_row(SharedString::from(format!("problem-file-{file_index}")), false, cx)
                    .child(chevron.text_color(palette.text_muted))
                    .child(ui::mirai_icon("file").text_color(palette.text_muted))
                    .child(div().flex_none().text_color(palette.text).child(name))
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(dir))
                    .child(meta_text(file.problems.len().to_string(), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        toggle_membership(&mut this.collapsed_problem_files, &path);
                        cx.notify();
                    })),
            )
            .children(rows)
    }

    fn render_problem(&self, file_index: usize, index: usize, path: &Path, problem: &Problem, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let (icon, color) = match problem.severity {
            ProblemSeverity::Error => (ui::mirai_icon("x-circle"), palette.red),
            ProblemSeverity::Warning => (ui::mirai_icon("warning"), palette.amber),
            ProblemSeverity::Info => (ui::mirai_icon("info"), palette.text_muted),
        };
        let (path, line) = (path.to_path_buf(), problem.line + 1);
        let group = SharedString::from(format!("problem-row-{file_index}-{index}"));
        let (fix_path, fix_problem) = (path.clone(), problem.clone());
        let (menu_view, menu_path, menu_problem) = (cx.entity(), path.clone(), problem.clone());
        // Hover swaps the line and column for Fix, which fills the chat box; nothing runs until Send.
        let fix = Button::new(SharedString::from(format!("problem-fix-{file_index}-{index}")))
            .outline()
            .small()
            .label("Fix")
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.fix_problem(&fix_path, &fix_problem, window, cx);
            }));
        let place = div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .child(meta_text(format!("Ln {}, Col {}", line, problem.column + 1), cx).group_hover(group.clone(), |style| style.invisible()))
            .child(div().absolute().right_0().pl(px(8.)).bg(palette.hover).invisible().group_hover(group.clone(), |style| style.visible()).child(fix));
        list_row(SharedString::from(format!("problem-{file_index}-{index}")), false, cx)
            .group(group)
            .pl(px(30.))
            .child(icon.text_color(color))
            .child(div().flex_1().min_w_0().truncate().child(problem.message.clone()))
            .child(place)
            .on_click(cx.listener(move |this, _, window, cx| this.open_file_at(path.clone(), Some(line), window, cx)))
            .context_menu(move |menu, _, _| problem_menu(menu, &menu_view, &menu_path, &menu_problem))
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
    fn project_rows_group_by_file_with_zero_based_lines() {
        use office::check_problems::{ProblemLevel, ProjectProblem};
        let row = |path: &str, line: u32, severity| ProjectProblem { path: path.into(), line, column: 4, severity, message: "bad".into(), check: "eslint".into() };
        let files = project_files_from(&[row("a.js", 3, ProblemLevel::Error), row("a.js", 9, ProblemLevel::Warning), row("b.js", 1, ProblemLevel::Error)], "F:/p");
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, Path::new("F:/p").join("a.js"));
        assert_eq!((files[0].problems[0].line, files[0].problems[0].column), (2, 3));
        assert_eq!(files[0].problems[1].message, "bad · eslint");
        assert_eq!(counts(&files), (2, 1));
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
