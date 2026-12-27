//! Pages (Usage, Database, Notes, Git graph, Brain, extension panels) open as tabs in the editor area's tab row,
//! the way VS Code opens Settings as an editor tab. Closing a page tab goes back to the editor.

use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::*;
use ui::kit::shell::tabs::{close_button, close_slot, tab_label, tab_shell};

use crate::{MiraiWindow, Page, SettingsTab};

/// Settings keeps one tab whatever its section; every other page is its own tab.
fn same_tab(a: Page, b: Page) -> bool {
    matches!((a, b), (Page::Settings(_), Page::Settings(_))) || a == b
}

fn page_label(page: Page) -> &'static str {
    match page {
        Page::Thread => "Editor",
        Page::Usage => "Usage",
        Page::Database => "Database",
        Page::Todo => "Todo",
        Page::Extensions => "Extensions",
        Page::Git => "Git",
        Page::Brain => "Brain",
        Page::Settings(SettingsTab::Accounts) => "Accounts",
        Page::Settings(_) => "Settings",
        Page::ExtPanel(_) => "Extension",
    }
}

fn page_icon(page: Page) -> Icon {
    ui::mirai_icon(match page {
        Page::Thread => "explorer",
        Page::Usage => "usage",
        Page::Database => "database",
        Page::Todo => "checklist",
        Page::Extensions => "extensions",
        Page::Git => "branch",
        Page::Brain => "brain",
        Page::Settings(SettingsTab::Accounts) => "workers",
        Page::Settings(_) => "settings",
        Page::ExtPanel(_) => "extensions",
    })
}

impl MiraiWindow {
    /// The page in front gets a tab, or takes over its tab (Settings moving between sections).
    pub(crate) fn note_open_page(&mut self) {
        let page = self.page;
        if page == Page::Thread {
            return;
        }
        match self.open_pages.iter_mut().find(|open| same_tab(**open, page)) {
            Some(open) => *open = page,
            None => self.open_pages.push(page),
        }
    }

    fn close_page_tab(&mut self, page: Page, cx: &mut Context<Self>) {
        self.open_pages.retain(|open| !same_tab(*open, page));
        if same_tab(self.page, page) {
            self.show_page(Page::Thread, cx);
        }
        cx.notify();
    }

    /// One tab per open page, for the editor area's tab row.
    pub(crate) fn render_page_tabs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.open_pages.iter().enumerate().map(|(index, &page)| self.render_page_tab(index, page, cx)).collect()
    }

    fn render_page_tab(&self, index: usize, page: Page, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let active = same_tab(self.page, page);
        let group = SharedString::from(format!("page-tab-{index}"));
        let title = match page {
            Page::ExtPanel(number) => self.ext_panel_title(number, cx),
            page => page_label(page).to_string(),
        };
        let view = cx.entity();
        let on_close = Box::new(move |_: &mut Window, cx: &mut App| view.update(cx, |this, cx| this.close_page(page, cx)));
        let close = close_button(("page-tab-close", index), "Close", &theme, on_close);
        tab_shell(group.clone(), active, &theme)
            .group(group.clone())
            .child(page_icon(page))
            .child(tab_label(title, false))
            .child(close_slot(close, active, group, &theme))
            .on_click(cx.listener(move |this, _, _, cx| {
                agent::sounds::play(agent::sounds::Sound::TabSwitch);
                this.show_page(page, cx);
            }))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_page(page, cx)))
            .into_any_element()
    }

    fn close_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if let Page::ExtPanel(number) = page {
            self.close_ext_panel(number, cx);
        }
        self.close_page_tab(page, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::same_tab;
    use crate::{Page, SettingsTab};

    #[test]
    fn settings_sections_share_one_tab() {
        assert!(same_tab(Page::Settings(SettingsTab::Look), Page::Settings(SettingsTab::Accounts)));
        assert!(!same_tab(Page::Usage, Page::Todo));
    }
}
