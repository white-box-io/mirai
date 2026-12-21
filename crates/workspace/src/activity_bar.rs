//! The thin strip on the left, like VS Code's activity bar: one home for the panel toggles and the pages.
//! Top: the side bar views (threads, explorer, search, source control, problems), then the pages. The terminal
//! opens from the title bar's bottom panel button or Ctrl+J.
//! Bottom: notifications, theme, settings. A lit view button hides the side bar when clicked, like VS Code.
//! It has the shell colour and no divider lines, so it reads as one surface with the title bar.
//! Icons look like Zed's status bar: small and muted, the open place in the accent colour.

use gpui_kit::component::Icon;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use hub::HubCall;
use ui_probe::ProbeExt as _;

use crate::keymap::{FocusProjectSearch, KEY_CONTEXT, OpenAccounts, OpenBrain, OpenDatabase, OpenExtensions, OpenSettings, OpenTodo, OpenUsage, ShowSourceControl, ToggleProblems, ToggleProjectPanel, ToggleSidebar};
use crate::layout_regions::SideView;
use crate::{MiraiWindow, Page, SettingsTab};

pub(crate) use ui::kit::shell::activity_bar::strip_button;
use ui::kit::shell::activity_bar::{activity_bar_frame, strip_group};

impl MiraiWindow {
    pub(crate) fn render_activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dark = self.hub.read().dark_theme;
        let settings_open = self.settings_modal_open();
        let top = strip_group()
            .child(
                strip_button("side-threads", ui::mirai_icon("threads"), self.side_view_shown(SideView::Threads), cx)
                    .tooltip_with_action("Threads", &ToggleSidebar, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side_view(SideView::Threads, cx))),
            )
            .child(
                strip_button("project-panel-toggle", ui::mirai_icon("explorer"), self.side_view_shown(SideView::Explorer), cx)
                    .tooltip_with_action("Explorer", &ToggleProjectPanel, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side_view(SideView::Explorer, cx))),
            )
            .child(
                strip_button("side-search", ui::mirai_icon("search"), self.side_view_shown(SideView::Search), cx)
                    .tooltip_with_action("Search", &FocusProjectSearch, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side_view(SideView::Search, cx))),
            )
            .child(
                strip_button("side-git", ui::mirai_icon("branch"), self.side_view_shown(SideView::Git), cx)
                    .tooltip_with_action("Source control", &ShowSourceControl, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side_view(SideView::Git, cx))),
            )
            .child(
                strip_button("side-problems", ui::mirai_icon("warning"), self.side_view_shown(SideView::Problems), cx)
                    .tooltip_with_action("Problems", &ToggleProblems, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side_view(SideView::Problems, cx))),
            )
            .child(
                strip_button("side-testing", ui::mirai_icon("check"), self.side_view_shown(SideView::Testing), cx)
                    .tooltip("Testing")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side_view(SideView::Testing, cx))),
            )
            .child(
                strip_button("side-debug", ui::mirai_icon("play"), self.side_view_shown(SideView::Debug), cx)
                    .tooltip("Run and Debug")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side_view(SideView::Debug, cx))),
            )
            .child(
                strip_button("side-extensions", ui::mirai_icon("extensions"), self.side_view_shown(SideView::Extensions), cx)
                    .tooltip_with_action("Extensions", &OpenExtensions, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_extensions(window, cx))),
            )
            .children(self.ext_activity_buttons(cx))
            .child(self.page_button("accounts-page", ui::mirai_icon("workers"), "Accounts, quotas and limits", &OpenAccounts, Page::Settings(SettingsTab::Accounts), cx))
            .child(self.page_button("usage-page", ui::mirai_icon("usage"), "Usage: tokens and cost", &OpenUsage, Page::Usage, cx))
            .child(self.page_button("todo-page", ui::mirai_icon("checklist"), "Todo and notes", &OpenTodo, Page::Todo, cx))
            .child(self.page_button("brain-page", ui::mirai_icon("brain"), "Project brain: what agents read, changed and noted", &OpenBrain, Page::Brain, cx))
            .child(self.page_button("database-page", ui::mirai_icon("database"), "Database: query, compare, pull, activity", &OpenDatabase, Page::Database, cx));
        let bottom = strip_group()
            .child(self.render_notification_bell(cx))
            .child(strip_button("theme-toggle", ui::mirai_icon(if dark { "sun" } else { "moon" }), false, cx).tooltip("Light or dark").on_click(cx.listener(move |this, _, _, cx| {
                this.hub.send(HubCall::SetTheme { dark: !dark });
                theme::set_dark(!dark, cx);
            })))
            .child(
                strip_button("settings", ui::mirai_icon("settings"), settings_open, cx)
                    .tooltip_with_action("Settings", &OpenSettings, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_settings_modal(cx))),
            );
        activity_bar_frame(::theme::sizes::ACTIVITY_BAR_WIDTH, top, bottom, cx).probe("activity-bar", "panel", "")
    }

    /// A page button opens its page, or goes back to the thread when the page is already shown.
    fn page_button(&self, id: &'static str, icon: Icon, tooltip: &'static str, action: &dyn Action, target: Page, cx: &mut Context<Self>) -> Button {
        let accounts_open = target == Page::Settings(SettingsTab::Accounts) && self.settings_modal.open == Some(SettingsTab::Accounts);
        let shown = self.page == target || accounts_open;
        strip_button(id, icon, shown, cx).tooltip_with_action(tooltip, action, Some(KEY_CONTEXT)).on_click(cx.listener(move |this, _, _, cx| {
            agent::sounds::play(agent::sounds::Sound::TabSwitch);
            if accounts_open {
                this.close_settings_modal(cx);
            } else if this.page == target {
                this.show_page(Page::Thread, cx);
            } else {
                match target {
                    Page::Usage => this.open_usage(cx),
                    Page::Todo => this.open_todo(cx),
                    Page::Brain => this.open_brain(cx),
                    Page::Settings(SettingsTab::Accounts) => this.open_accounts(cx),
                    Page::Database => this.open_database(cx),
                    _ => this.show_page(target, cx),
                }
            }
        }))
    }

    pub(crate) fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if let Page::Settings(tab) = page {
            self.open_settings(tab, cx);
            return;
        }
        self.page = page;
        cx.notify();
    }
}
