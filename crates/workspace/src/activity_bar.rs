//! The thin strip on the left, like VS Code's activity bar, cut down to what is used most.
//! Top: Threads, Explorer, Source control, Extensions (opens the Extensions menu), the pinned extensions' buttons,
//! then More (opens the More menu with the other side views and the pages). The terminal opens from the title bar's
//! bottom panel button or Ctrl+J.
//! Bottom: notifications, theme, settings. A lit view button hides the side bar when clicked, like VS Code.
//! It has the shell colour and no divider lines, so it reads as one surface with the title bar.
//! Icons are Zed's (`assets/icons/zed-*.svg`): small and muted, the open place in the accent colour.

mod extensions_menu;
mod menu_state;
mod more_menu;

use gpui_kit::*;
use hub::HubCall;
use ui_probe::ProbeExt as _;

use crate::keymap::{KEY_CONTEXT, OpenExtensions, OpenSettings, ShowSourceControl, ToggleProjectPanel, ToggleSidebar};
use crate::layout_regions::SideView;
use crate::{MiraiWindow, Page, SettingsTab};

pub(crate) use menu_state::{ActivityMenu, ActivityMenus};
pub(crate) use ui::kit::shell::activity_bar::strip_button;
use ui::kit::shell::activity_bar::{activity_bar_frame, strip_group};

impl MiraiWindow {
    pub(crate) fn render_activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let top = strip_group()
            .child(self.side_view_button("side-threads", "zed-threads_sidebar_left_open", "Threads", &ToggleSidebar, SideView::Threads, cx))
            .child(self.side_view_button("project-panel-toggle", "zed-file_tree", "Explorer", &ToggleProjectPanel, SideView::Explorer, cx))
            .child(self.side_view_button("side-git", "zed-git_branch", "Source control", &ShowSourceControl, SideView::Git, cx))
            .child(self.extensions_button(cx))
            .children(self.ext_activity_buttons(cx))
            .child(self.more_button(cx));
        let bottom = strip_group().child(self.render_notification_bell(cx)).child(self.theme_button(cx)).child(self.settings_button(cx));
        activity_bar_frame(::theme::sizes::ACTIVITY_BAR_WIDTH, top, bottom, cx).probe("activity-bar", "panel", "")
    }

    fn side_view_button(&self, id: &'static str, icon: &'static str, tooltip: &'static str, action: &dyn Action, view: SideView, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        strip_button(id, ui::mirai_icon(icon), self.side_view_shown(view), cx)
            .tooltip_with_action(tooltip, action, Some(KEY_CONTEXT))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_side_view(view, cx)))
    }

    /// Opens the Extensions menu: pinned and installed extensions, and the way to the Extensions view.
    fn extensions_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = strip_button("side-extensions", ui::mirai_icon("zed-blocks"), self.extensions_menu_lit(cx), cx)
            .tooltip_with_action("Extensions", &OpenExtensions, Some(KEY_CONTEXT))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_activity_menu(ActivityMenu::Extensions, window, cx)));
        let menu = self.activity_menu_open(ActivityMenu::Extensions).then(|| self.render_extensions_menu(cx));
        self.activity_menu_anchor(ActivityMenu::Extensions, button, menu, cx)
    }

    /// Opens the More menu: the other side views and the pages.
    fn more_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = strip_button("activity-more", ui::mirai_icon("zed-ellipsis"), self.more_menu_lit(), cx)
            .tooltip("More")
            .on_click(cx.listener(|this, _, window, cx| this.toggle_activity_menu(ActivityMenu::More, window, cx)));
        let menu = self.activity_menu_open(ActivityMenu::More).then(|| self.render_activity_more_menu(cx));
        self.activity_menu_anchor(ActivityMenu::More, button, menu, cx)
    }

    fn theme_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dark = self.hub.read().dark_theme;
        strip_button("theme-toggle", ui::mirai_icon(if dark { "sun" } else { "moon" }), false, cx).tooltip("Light or dark").on_click(cx.listener(move |this, _, _, cx| {
            this.hub.send(HubCall::SetTheme { dark: !dark });
            theme::set_dark(!dark, cx);
        }))
    }

    fn settings_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        strip_button("settings", ui::mirai_icon("zed-settings"), self.settings_modal_open(), cx)
            .tooltip_with_action("Settings", &OpenSettings, Some(KEY_CONTEXT))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_settings_modal(cx)))
    }

    /// Whether `target` shows now. Accounts lives in the settings modal.
    pub(crate) fn page_shown(&self, target: Page) -> bool {
        let accounts_open = target == Page::Settings(SettingsTab::Accounts) && self.settings_modal.open == Some(SettingsTab::Accounts);
        self.page == target || accounts_open
    }

    /// A page row in the More menu: opens its page, or goes back to the thread when the page already shows.
    pub(crate) fn toggle_page(&mut self, target: Page, cx: &mut Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::TabSwitch);
        let accounts_open = target == Page::Settings(SettingsTab::Accounts) && self.settings_modal.open == Some(SettingsTab::Accounts);
        if accounts_open {
            self.close_settings_modal(cx);
        } else if self.page == target {
            self.show_page(Page::Thread, cx);
        } else {
            match target {
                Page::Usage => self.open_usage(cx),
                Page::Todo => self.open_todo(cx),
                Page::Brain => self.open_brain(cx),
                Page::Settings(SettingsTab::Accounts) => self.open_accounts(cx),
                Page::Database => self.open_database(cx),
                _ => self.show_page(target, cx),
            }
        }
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
