//! The ⋯ menu: Views (Problems, Testing, Debug), Tools (the pages and drawers), then Extensions.

use std::path::PathBuf;

use gpui_kit::*;
use ui::kit::shell::launcher_menu::{launcher_heading, launcher_icon, launcher_row, launcher_separator, launcher_surface, shortcut_label};

use crate::keymap::{OpenAccounts, OpenBrain, OpenDatabase, OpenTodo, OpenUsage, ToggleProblems};
use crate::layout_regions::SideView;
use crate::{MiraiWindow, Page, SettingsTab};

const MORE_MENU_WIDTH: Pixels = px(230.);
/// Long menus scroll.
const LIST_MAX_HEIGHT: Pixels = px(560.);

/// The shortcut in force for each command (keybindings.json included), read once per menu render.
pub(super) struct Shortcuts(Vec<crate::keymap::Command>);

impl Shortcuts {
    pub(super) fn load() -> Self {
        Self(crate::keymap::commands())
    }

    pub(super) fn of(&self, action: &dyn Action) -> Option<SharedString> {
        let command = self.0.iter().find(|command| (command.action)().name() == action.name())?;
        command.key.as_ref().map(|key| shortcut_label(key).into())
    }
}

impl MiraiWindow {
    pub(super) fn render_activity_more_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let keys = Shortcuts::load();
        let problem_count = self.problem_total(cx);
        let problems_meta = if problem_count > 0 { Some(problem_count.to_string().into()) } else { keys.of(&ToggleProblems) };
        let list = div()
            .id("more-menu-list")
            .max_h(LIST_MAX_HEIGHT)
            .overflow_y_scroll()
            .child(launcher_heading("Views", cx))
            .child(self.more_view_row("more-problems", "error", "Problems", SideView::Problems, problems_meta, cx))
            .child(self.more_view_row("more-testing", "check", "Testing", SideView::Testing, None, cx))
            .child(self.more_view_row("more-debug", "code", "Debug", SideView::Debug, Some("F5".into()), cx))
            .child(launcher_separator(cx))
            .child(launcher_heading("Tools", cx))
            .child(self.more_page_row("more-database", "database", "Database", Page::Database, keys.of(&OpenDatabase), cx))
            .child(self.more_page_row("more-todo", "file", "Notes", Page::Todo, keys.of(&OpenTodo), cx))
            .child(self.more_prompts_row(cx))
            .child(self.more_page_row("more-brain", "activity", "Brain", Page::Brain, keys.of(&OpenBrain), cx))
            .child(self.more_connectors_row(cx))
            .child(self.more_server_row(cx))
            .child(self.more_page_row("more-usage", "usage", "Usage", Page::Usage, keys.of(&OpenUsage), cx))
            .child(self.more_page_row("more-accounts", "users", "Accounts", Page::Settings(SettingsTab::Accounts), keys.of(&OpenAccounts), cx))
            .child(launcher_separator(cx))
            .child(launcher_heading("Extensions", cx))
            .children(self.extension_menu_rows(&keys, cx));
        launcher_surface(MORE_MENU_WIDTH, cx).child(list).into_any_element()
    }

    /// Errors plus warnings, counted the way the status bar counts them.
    fn problem_total(&self, cx: &App) -> usize {
        let (errors, warnings) = self.project_scope_counts().unwrap_or_else(|| {
            let (editor_errors, editor_warnings) = self.editor_pane.read(cx).problem_counts();
            let (task_errors, task_warnings) = self.task_runs.problems.counts();
            (editor_errors + task_errors, editor_warnings + task_warnings)
        });
        errors + warnings
    }

    fn more_view_row(&self, id: &'static str, icon: &'static str, label: &'static str, view: SideView, meta: Option<SharedString>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active = self.side_view_shown(view);
        launcher_row(id, launcher_icon(icon, active, cx), label, meta, active, cx).on_click(cx.listener(move |this, _, _, cx| {
            this.close_activity_menu(cx);
            this.show_side_view(view, cx);
        }))
    }

    fn more_page_row(&self, id: &'static str, icon: &'static str, label: &'static str, page: Page, shortcut: Option<SharedString>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active = self.page_shown(page);
        launcher_row(id, launcher_icon(icon, active, cx), label, shortcut, active, cx).on_click(cx.listener(move |this, _, _, cx| {
            this.close_activity_menu(cx);
            this.toggle_page(page, cx);
        }))
    }

    fn more_prompts_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        launcher_row("more-prompts", launcher_icon("threads", false, cx), "Prompts", None, false, cx).on_click(cx.listener(|this, _, window, cx| {
            this.close_activity_menu(cx);
            this.open_prompts_drawer(window, cx);
        }))
    }

    fn more_connectors_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        launcher_row("more-connectors", launcher_icon("extensions", false, cx), "Connectors", None, false, cx).on_click(cx.listener(|this, _, _, cx| {
            this.close_activity_menu(cx);
            this.open_settings(SettingsTab::Connectors, cx);
        }))
    }

    fn more_server_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        launcher_row("more-server-browser", launcher_icon("globe", false, cx), "Server browser", None, false, cx).on_click(cx.listener(|this, _, window, cx| {
            this.close_activity_menu(cx);
            this.open_server_browser(PathBuf::from(this.project_root.to_string()), window, cx);
        }))
    }
}
