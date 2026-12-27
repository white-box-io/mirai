//! The sidebar's view tabs (`tab_row.rs`), the ⋯ menu with the other views, tools and extensions (`more_menu.rs`,
//! `extension_rows.rs`, `menu_state.rs`), and opening the pages.

mod extension_rows;
mod menu_state;
mod more_menu;
mod tab_row;

use gpui_kit::*;

use crate::{MiraiWindow, Page, SettingsTab};

pub(crate) use menu_state::{ActivityMenu, ActivityMenus};

impl MiraiWindow {
    /// Whether `target` shows now. Accounts lives in the settings modal.
    pub(crate) fn page_shown(&self, target: Page) -> bool {
        let accounts_open = target == Page::Settings(SettingsTab::Accounts) && self.settings_modal.open == Some(SettingsTab::Accounts);
        self.page == target || accounts_open
    }

    /// A page row in the ⋯ menu: opens its page, or goes back to the thread when the page already shows.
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
