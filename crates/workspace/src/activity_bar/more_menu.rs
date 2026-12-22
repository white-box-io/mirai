//! The More menu: the side views and pages that left the strip. SIDE VIEWS (Search, Problems, Testing, Run and
//! Debug), then PAGES (Accounts, Usage, Todo and notes, Project brain, Database). Each row does what its strip button
//! did: it shows the view or page, or hides it when it already shows.

use gpui_kit::*;
use ui::kit::shell::launcher_menu::{launcher_heading, launcher_icon, launcher_row, launcher_separator, launcher_surface, shortcut_label};

use crate::keymap::{FocusProjectSearch, OpenAccounts, OpenBrain, OpenDatabase, OpenTodo, OpenUsage, ToggleProblems};
use crate::layout_regions::SideView;
use crate::{MiraiWindow, Page, SettingsTab};

const MORE_MENU_WIDTH: Pixels = px(248.);

const MORE_SIDE_VIEWS: [SideView; 4] = [SideView::Search, SideView::Problems, SideView::Testing, SideView::Debug];
const MORE_PAGES: [Page; 5] = [Page::Settings(SettingsTab::Accounts), Page::Usage, Page::Todo, Page::Brain, Page::Database];

/// The shortcut in force for each command (keybindings.json included), read once per menu render.
pub(crate) struct Shortcuts(Vec<crate::keymap::Command>);

impl Shortcuts {
    pub(crate) fn load() -> Self {
        Self(crate::keymap::commands())
    }

    pub(crate) fn of(&self, action: &dyn Action) -> Option<SharedString> {
        let command = self.0.iter().find(|command| (command.action)().name() == action.name())?;
        command.key.as_ref().map(|key| shortcut_label(key).into())
    }
}

impl MiraiWindow {
    /// The More button is lit while its menu is open or one of its views or pages shows.
    pub(crate) fn more_menu_lit(&self) -> bool {
        self.activity_menu_open(super::ActivityMenu::More) || MORE_SIDE_VIEWS.into_iter().any(|view| self.side_view_shown(view)) || MORE_PAGES.into_iter().any(|page| self.page_shown(page))
    }

    pub(crate) fn render_activity_more_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let keys = Shortcuts::load();
        launcher_surface(MORE_MENU_WIDTH, cx)
            .child(launcher_heading("SIDE VIEWS", cx))
            .child(self.more_side_view_row("more-search", "zed-magnifying_glass", "Search", SideView::Search, keys.of(&FocusProjectSearch), cx))
            .child(self.more_side_view_row("more-problems", "zed-warning", "Problems", SideView::Problems, keys.of(&ToggleProblems), cx))
            .child(self.more_side_view_row("more-testing", "zed-check_double", "Testing", SideView::Testing, None, cx))
            .child(self.more_side_view_row("more-debug", "zed-debug", "Run and Debug", SideView::Debug, None, cx))
            .child(launcher_separator(cx))
            .child(launcher_heading("PAGES", cx))
            .child(self.more_page_row("more-accounts", "zed-user_group", "Accounts", Page::Settings(SettingsTab::Accounts), keys.of(&OpenAccounts), cx))
            .child(self.more_page_row("more-usage", "zed-signal_high", "Usage", Page::Usage, keys.of(&OpenUsage), cx))
            .child(self.more_page_row("more-todo", "zed-list_todo", "Todo and notes", Page::Todo, keys.of(&OpenTodo), cx))
            .child(self.more_page_row("more-brain", "zed-tool_think", "Project brain", Page::Brain, keys.of(&OpenBrain), cx))
            .child(self.more_page_row("more-database", "zed-server", "Database", Page::Database, keys.of(&OpenDatabase), cx))
            .into_any_element()
    }

    fn more_side_view_row(&self, id: &'static str, icon: &'static str, label: &'static str, view: SideView, shortcut: Option<SharedString>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active = self.side_view_shown(view);
        launcher_row(id, launcher_icon(icon, active, cx), label, shortcut, active, cx).on_click(cx.listener(move |this, _, _, cx| {
            this.close_activity_menu(cx);
            this.toggle_side_view(view, cx);
        }))
    }

    fn more_page_row(&self, id: &'static str, icon: &'static str, label: &'static str, page: Page, shortcut: Option<SharedString>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active = self.page_shown(page);
        launcher_row(id, launcher_icon(icon, active, cx), label, shortcut, active, cx).on_click(cx.listener(move |this, _, _, cx| {
            this.close_activity_menu(cx);
            this.toggle_page(page, cx);
        }))
    }
}
