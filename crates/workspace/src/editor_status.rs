//! Status bar items that follow the editor: problem counts, cursor, indentation, encoding, line ending, language.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use std::path::Path;

use crate::MiraiWindow;
use crate::keymap::GoToLine;
use crate::status_bar::status_divider;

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
    crate::status_bar::status_segment(id, cx)
}

impl MiraiWindow {
    pub(crate) fn refresh_git_branch(&mut self) {
        self.git_branch = read_git_branch(Path::new(&self.project_root));
    }

    pub(crate) fn show_git_panel(&mut self, cx: &mut Context<Self>) {
        self.open_dock_pane(crate::dock_tabs::DockPane::Git, cx);
    }

    pub(crate) fn render_problem_counts(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        // With the Problems view on Project, the count is the project checks' count, so both agree.
        let (errors, warnings) = self.project_scope_counts().unwrap_or_else(|| {
            let (editor_errors, editor_warnings) = self.editor_pane.read(cx).problem_counts();
            // A task's problems count too (a file both report may count twice here; the panel shows them once).
            let (task_errors, task_warnings) = self.task_runs.problems.counts();
            (editor_errors + task_errors, editor_warnings + task_warnings)
        });
        let count = |icon: &'static str, color: Hsla, number: usize| h_flex().gap(px(6.)).items_center().child(ui::mirai_icon(icon).size(ui::kit::tokens::ICON_14).text_color(color)).child(number.to_string());
        let tooltip = SharedString::from(match (errors, warnings) {
            (0, 0) => "No problems".to_string(),
            _ => format!("{errors} error{} · {warnings} warning{}", if errors == 1 { "" } else { "s" }, if warnings == 1 { "" } else { "s" }),
        });
        status_item("status-problems", cx)
            .gap(px(10.))
            .text_color(palette.text_soft)
            .child(count("error", palette.red, errors))
            .child(count("warning", palette.amber, warnings))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| this.set_problems_open(true, cx)))
    }

    /// Cursor and language of the shown file; indentation, encoding and line ending are in the language's menu.
    pub(crate) fn render_editor_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let status = self.editor_pane.read(cx).active_status(cx)?;
        let cursor = status_item("status-cursor", cx)
            .font_family(cx.theme().mono_font_family.clone())
            .child(format!("Ln {}, Col {}", status.line, status.column))
            .on_click(cx.listener(|this, _, window, cx| this.on_go_to_line(&GoToLine, window, cx)));
        Some(
            h_flex()
                .h_full()
                .gap(px(16.))
                .items_center()
                .child(status_divider(cx))
                .child(cursor)
                .child(status_divider(cx))
                .child(self.render_language_menu(status, cx))
                .into_any_element(),
        )
    }

    fn render_language_menu(&self, status: editor_pane::EditorStatus, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = theme::palette(cx).text_muted;
        let language = editor_pane::language_label(status.language);
        let indent = status.indent_label();
        let (encoding, line_ending) = (status.encoding, status.line_ending);
        let tooltip = SharedString::from(format!("{indent} · {encoding} · {line_ending}"));
        let content = h_flex()
            .gap(px(6.))
            .items_center()
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(muted)
            .child(ui::mirai_icon("code").size(ui::kit::tokens::ICON_14).text_color(muted))
            .child(language);
        let view = cx.entity();
        Button::new("status-language").ghost().h(px(27.)).px(px(0.)).child(content).tooltip(tooltip).dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
            let (encoding_view, ending_view) = (view.clone(), view.clone());
            ui::picker_menu(
                menu.item(PopupMenuItem::label(indent.clone()))
                    .item(PopupMenuItem::new(format!("{encoding}: reopen or save with encoding")).on_click(move |_, window, cx| encoding_view.update(cx, |this, cx| this.open_encoding_picker(window, cx))))
                    .item(PopupMenuItem::new(format!("{line_ending}: convert line endings")).on_click(move |_, window, cx| ending_view.update(cx, |this, cx| this.toggle_editor_line_ending(window, cx)))),
            )
        })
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
