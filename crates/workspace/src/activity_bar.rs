//! The thin strip on the left, like VS Code's activity bar: one home for the panel toggles and the pages.
//! Top: new thread, threads, the dock panes (files, terminal), then the pages. Bottom: notifications, theme, settings.
//! It has the shell colour and no divider lines, so it reads as one surface with the title bar.
//! Icons look like Zed's status bar: small and muted, the open place in the accent colour.

use gpui_kit::component::Icon;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use hub::HubCall;
use ui_probe::ProbeExt as _;

use crate::dock_tabs::DockPane;
use crate::keymap::{KEY_CONTEXT, NewThread, OpenAccounts, OpenDatabase, OpenExtensions, OpenQrStudio, OpenSettings, OpenTodo, OpenUsage, ToggleClaudePanel, ToggleProjectPanel, ToggleSidebar};
use crate::{MiraiWindow, Page, SettingsTab};

pub(crate) use ui::kit::shell::activity_bar::strip_button;
use ui::kit::shell::activity_bar::{activity_bar_frame, strip_group};

impl MiraiWindow {
    pub(crate) fn render_activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dark = self.hub.read().dark_theme;
        let page = self.page;
        let settings_open = matches!(page, Page::Settings(_));
        let top = strip_group()
            .child(strip_button("new-thread", ui::mirai_icon("new-thread"), false, cx).tooltip_with_action("New thread", &NewThread, Some(KEY_CONTEXT)).on_click(cx.listener(|this, _, _, cx| this.new_thread(None, cx))))
            .child(
                strip_button("sidebar-toggle", ui::mirai_icon("threads"), self.show_sidebar, cx)
                    .tooltip_with_action("Threads", &ToggleSidebar, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .child(
                strip_button("project-panel-toggle", ui::mirai_icon("explorer"), self.dock.shows(DockPane::Explorer), cx)
                    .tooltip_with_action("Files", &ToggleProjectPanel, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_project_panel(cx))),
            )
            .child(
                strip_button("claude-panel-toggle", ui::mirai_icon("terminal"), self.dock.shows(DockPane::Terminal), cx)
                    .tooltip_with_action("Terminal", &ToggleClaudePanel, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dock_pane(DockPane::Terminal, cx))),
            )
            .child(self.page_button("accounts-page", ui::mirai_icon("workers"), "Accounts, quotas and limits", &OpenAccounts, Page::Settings(SettingsTab::Accounts), cx))
            .child(self.page_button("usage-page", ui::mirai_icon("usage"), "Usage: tokens and cost", &OpenUsage, Page::Usage, cx))
            .child(self.page_button("todo-page", ui::mirai_icon("checklist"), "Todo and notes", &OpenTodo, Page::Todo, cx))
            .child(self.page_button("database-page", ui::mirai_icon("database"), "Database: query, compare, pull, activity", &OpenDatabase, Page::Database, cx))
            .child(self.page_button("qr-studio-page", ui::mirai_icon("qr-studio"), "QR Studio: QR codes to print-ready PDF", &OpenQrStudio, Page::QrStudio, cx))
            .child(self.page_button("extensions-page", ui::mirai_icon("extensions"), "Extensions: themes, icons, languages", &OpenExtensions, Page::Extensions, cx));
        let bottom = strip_group()
            .child(self.render_notification_bell(cx))
            .child(strip_button("theme-toggle", ui::mirai_icon(if dark { "sun" } else { "moon" }), false, cx).tooltip("Light or dark").on_click(cx.listener(move |this, _, _, cx| {
                this.hub.send(HubCall::SetTheme { dark: !dark });
                theme::set_dark(!dark, cx);
            })))
            .child(
                strip_button("settings", ui::mirai_icon("settings"), settings_open, cx)
                    .tooltip_with_action("Settings", &OpenSettings, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| match this.page {
                        Page::Settings(_) => this.show_page(Page::Thread, cx),
                        _ => this.open_settings(SettingsTab::Look, cx),
                    })),
            );
        activity_bar_frame(::theme::sizes::ACTIVITY_BAR_WIDTH, top, bottom, cx).probe("activity-bar", "panel", "")
    }

    /// A page button opens its page, or goes back to the thread when the page is already shown.
    fn page_button(&self, id: &'static str, icon: Icon, tooltip: &'static str, action: &dyn Action, target: Page, cx: &mut Context<Self>) -> Button {
        let shown = self.page == target;
        strip_button(id, icon, shown, cx).tooltip_with_action(tooltip, action, Some(KEY_CONTEXT)).on_click(cx.listener(move |this, _, window, cx| {
            agent::sounds::play(agent::sounds::Sound::TabSwitch);
            if this.page == target {
                this.show_page(Page::Thread, cx);
            } else {
                match target {
                    Page::Extensions => this.open_extensions(window, cx),
                    Page::Usage => this.open_usage(cx),
                    Page::Todo => this.open_todo(cx),
                    Page::Settings(SettingsTab::Accounts) => this.open_accounts(cx),
                    Page::Database => this.open_database(cx),
                    Page::QrStudio => this.open_qr_studio(window, cx),
                    _ => this.show_page(target, cx),
                }
            }
        }))
    }

    pub(crate) fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }
}
