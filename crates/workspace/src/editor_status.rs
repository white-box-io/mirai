//! Status bar items that follow the editor: git branch, problem counts, cursor, indentation, encoding, line ending, language.

use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use std::path::Path;

use crate::MiraiWindow;
use crate::keymap::GoToLine;

/// "main" from "ref: refs/heads/main"; the short hash when HEAD points at a commit.
pub(crate) fn branch_from_head(head: &str) -> Option<String> {
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(branch) => Some(branch.to_string()),
        None => (head.len() >= 7 && head.chars().all(|character| character.is_ascii_hexdigit())).then(|| head[..7].to_string()),
    }
}

pub(crate) fn read_git_branch(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git").join("HEAD")).ok()?;
    branch_from_head(&head)
}

fn status_item(id: &'static str, cx: &App) -> Stateful<gpui::Div> {
    let hover = cx.theme().list_hover;
    h_flex().id(id).gap_1().px_1().rounded(cx.theme().radius).items_center().cursor_pointer().hover(move |style| style.bg(hover))
}

impl MiraiWindow {
    pub(crate) fn refresh_git_branch(&mut self) {
        self.git_branch = read_git_branch(Path::new(&self.project_root));
    }

    pub(crate) fn show_git_panel(&mut self, cx: &mut Context<Self>) {
        self.open_dock_pane(crate::dock_tabs::DockPane::Git, cx);
    }

    pub(crate) fn render_git_branch(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let branch = self.git_branch.clone()?;
        Some(
            status_item("status-git-branch", cx)
                .child(ui::mirai_icon("branch").small())
                .child(branch)
                .on_click(cx.listener(|this, _, _, cx| this.show_git_panel(cx))),
        )
    }

    pub(crate) fn render_problem_counts(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (editor_errors, editor_warnings) = self.editor_pane.read(cx).problem_counts();
        // A task's problems count too (a file both report may count twice here; the panel shows them once).
        let (task_errors, task_warnings) = self.task_runs.problems.counts();
        let (errors, warnings) = (editor_errors + task_errors, editor_warnings + task_warnings);
        status_item("status-problems", cx)
            .child(ui::mirai_icon("x-circle").small().text_color(if errors > 0 { theme.danger } else { theme.muted_foreground }))
            .child(errors.to_string())
            .child(ui::mirai_icon("warning").small().text_color(if warnings > 0 { theme.warning } else { theme.muted_foreground }))
            .child(warnings.to_string())
            .on_click(cx.listener(|this, _, _, cx| this.set_problems_open(true, cx)))
    }

    /// Cursor, indentation, encoding, line ending and language of the shown file.
    pub(crate) fn render_editor_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let status = self.editor_pane.read(cx).active_status(cx)?;
        let language = editor_pane::language_label(status.language);
        Some(
            h_flex()
                .gap_1()
                .items_center()
                .child(status_item("status-cursor", cx).child(format!("Ln {}, Col {}", status.line, status.column)).on_click(cx.listener(|this, _, window, cx| this.on_go_to_line(&GoToLine, window, cx))))
                .child(div().px_1().child(format!("Spaces: {}", status.tab_size)))
                .child(status_item("status-encoding", cx).child(status.encoding).tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Reopen or save with another encoding").build(window, cx)).on_click(cx.listener(|this, _, window, cx| this.open_encoding_picker(window, cx))))
                .child(status_item("status-line-ending", cx).child(status.line_ending).tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Click to convert line endings").build(window, cx)).on_click(cx.listener(|this, _, window, cx| this.toggle_editor_line_ending(window, cx))))
                .child(div().px_1().child(language))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn branch_names_come_from_head() {
        assert_eq!(branch_from_head("ref: refs/heads/main\n"), Some("main".to_string()));
        assert_eq!(branch_from_head("ref: refs/heads/feature/x\n"), Some("feature/x".to_string()));
    }

    #[::core::prelude::v1::test]
    fn detached_head_shows_a_short_hash() {
        assert_eq!(branch_from_head("ea77eac1234567890abcdef\n"), Some("ea77eac".to_string()));
        assert_eq!(branch_from_head("garbage"), None);
    }
}
