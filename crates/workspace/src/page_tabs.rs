//! Pages (Settings, Usage, Todo, Database, Extensions) open as tabs in the editor area's strip, next to the
//! Editor and Browser tabs, the way VS Code opens Settings as an editor tab. Closing a page tab goes back to
//! the editor; the activity bar still jumps straight to a page.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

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

    /// One tab per open page, for the editor area's strip.
    pub(crate) fn render_page_tabs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let selected_fill = ui::kit::tokens::sidebar_selected(cx);
        self.open_pages
            .iter()
            .enumerate()
            .map(|(index, &page)| {
                let active = same_tab(self.page, page);
                let color = if active { ui::kit::tokens::foreground(cx) } else { theme.muted_foreground };
                h_flex()
                    .id(("page-tab", index))
                    .h_full()
                    .flex_none()
                    .pl_2()
                    .pr_1()
                    .gap_1p5()
                    .items_center()
                    .cursor_pointer()
                    .text_size(ui::synara::ui_size(cx))
                    .text_color(color)
                    .when(active, |tab| tab.bg(selected_fill))
                    .child(page_icon(page).text_color(color))
                    .child(match page {
                        Page::ExtPanel(number) => self.ext_panel_title(number, cx),
                        page => page_label(page).to_string(),
                    })
                    .child(
                        Button::new(("page-tab-close", index))
                            .ghost()
                            .with_size(px(24.))
                            .rounded(ui::kit::tokens::button_radius())
                            .icon(ui::mirai_icon("close").text_color(theme.muted_foreground))
                            .tooltip(format!("Close {}", page_label(page)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Page::ExtPanel(number) = page {
                                    this.close_ext_panel(number, cx);
                                }
                                this.close_page_tab(page, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        agent::sounds::play(agent::sounds::Sound::TabSwitch);
                        this.show_page(page, cx);
                    }))
                    .into_any_element()
            })
            .collect()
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
