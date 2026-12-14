//! The right dock's pane kinds and its tab strip (tabs, "+" menu, maximize), like Synara's RightDock.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;

const STRIP_HEIGHT: Pixels = px(32.);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DockPane {
    Explorer,
    Terminal,
    Git,
    Search,
    Browser,
}

impl DockPane {
    /// Every pane, in the order of the "+" menu.
    pub(crate) const ALL: [DockPane; 5] = [DockPane::Explorer, DockPane::Terminal, DockPane::Git, DockPane::Search, DockPane::Browser];

    pub(crate) fn label(self) -> &'static str {
        match self {
            DockPane::Explorer => "Explorer",
            DockPane::Terminal => "Terminal",
            DockPane::Git => "Git",
            DockPane::Search => "Search",
            DockPane::Browser => "Browser",
        }
    }

    pub(crate) fn icon(self) -> Icon {
        match self {
            DockPane::Explorer => ui::mirai_icon("explorer"),
            DockPane::Terminal => ui::mirai_icon("terminal"),
            DockPane::Git => ui::mirai_icon("branch"),
            DockPane::Search => ui::mirai_icon("search"),
            DockPane::Browser => ui::mirai_icon("globe"),
        }
    }

    /// The name saved in preferences.
    pub(crate) fn key(self) -> &'static str {
        match self {
            DockPane::Explorer => "explorer",
            DockPane::Terminal => "terminal",
            DockPane::Git => "git",
            DockPane::Search => "search",
            DockPane::Browser => "browser",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<DockPane> {
        DockPane::ALL.into_iter().find(|pane| pane.key() == key)
    }

    /// Terminal and Browser can be added again; the others switch to the open tab.
    pub(crate) fn allows_many(self) -> bool {
        matches!(self, DockPane::Terminal | DockPane::Browser)
    }
}

/// One tab in the dock. `id` ties it to its terminal panel or browser; `number` is the "2" in "Browser 2".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DockTab {
    pub pane: DockPane,
    pub id: u32,
    pub number: u32,
    /// Pinned browser tabs sit first in the strip and show only their icon.
    pub pinned: bool,
}

impl MiraiWindow {
    /// "Browser 2", or the page title (host while untitled) for a browser that has a page.
    fn dock_tab_label(&self, tab: &DockTab) -> String {
        if tab.pane == DockPane::Browser {
            if let Some(page_label) = self.browsers.get(&tab.id).and_then(|browser| browser.page_label()) {
                return page_label;
            }
        }
        if tab.pane.allows_many() && tab.number > 1 { format!("{} {}", tab.pane.label(), tab.number) } else { tab.pane.label().to_string() }
    }

    pub(crate) fn render_dock_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let selected_fill = ui::kit::tokens::sidebar_selected(cx);
        // All browser tabs show as one "Browser" dock tab; the pane has its own tab strip.
        let browser_count = self.dock.tabs.iter().filter(|tab| tab.pane == DockPane::Browser).count();
        let first_browser = self.dock.tabs.iter().position(|tab| tab.pane == DockPane::Browser);
        let browser_in_front = self.dock.active_pane() == Some(DockPane::Browser);
        let tabs: Vec<AnyElement> = self
            .dock
            .tabs
            .iter()
            .enumerate()
            .filter(|(index, tab)| tab.pane != DockPane::Browser || Some(*index) == first_browser)
            .map(|(index, tab)| {
                let pane = tab.pane;
                let is_browser = pane == DockPane::Browser;
                let label = if is_browser { if browser_count > 1 { format!("Browser · {browser_count}") } else { "Browser".to_string() } } else { self.dock_tab_label(tab) };
                let active = if is_browser { browser_in_front } else { index == self.dock.active };
                let color = if active { ui::kit::tokens::foreground(cx) } else { theme.muted_foreground };
                h_flex()
                    .id(("dock-tab", index))
                    .h(px(26.))
                    .flex_shrink(1.)
                    .min_w(px(84.))
                    .pl_2()
                    .pr_1()
                    .gap_1p5()
                    .items_center()
                    .cursor_pointer()
                    .text_size(ui::synara::ui_size(cx))
                    .text_color(color)
                    .when(active, |tab| tab.bg(selected_fill))
                    .child(pane.icon().text_color(color))
                    .child(div().flex_1().min_w_0().max_w(px(140.)).truncate().child(label))
                    .child(
                        Button::new(("dock-tab-close", index))
                            .ghost()
                            .with_size(px(24.))
                            .rounded(ui::kit::tokens::BUTTON_RADIUS)
                            .icon(ui::mirai_icon("close").text_color(theme.muted_foreground))
                            .tooltip(if is_browser { "Close all browser tabs" } else { "Close" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if is_browser {
                                    this.close_all_browser_tabs(cx);
                                } else {
                                    this.close_dock_tab(index, cx);
                                }
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_browser {
                            this.show_last_browser_tab(cx);
                        } else {
                            this.select_dock_tab(index, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        let view = cx.entity();
        let add_menu = Button::new("dock-add")
            .ghost()
            .with_size(px(32.))
            .rounded(ui::kit::tokens::BUTTON_RADIUS)
            .icon(ui::mirai_icon("new-thread").text_color(cx.theme().muted_foreground))
            .tooltip("Add a pane")
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu;
                for pane in DockPane::ALL {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(pane.label()).on_click(move |_, _, cx| view.update(cx, |this, cx| this.add_dock_pane(pane, cx))));
                }
                ui::picker_menu(menu)
            });
        let maximized = self.dock.maximized;
        h_flex()
            .h(STRIP_HEIGHT)
            .w_full()
            .flex_none()
            .px_1()
            .gap_0p5()
            .items_center()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(h_flex().id("dock-tabs").flex_1().min_w_0().gap_0p5().overflow_x_scroll().children(tabs))
            .child(add_menu)
            .child(
                Button::new("dock-maximize")
                    .ghost()
                    .with_size(px(32.))
                    .rounded(ui::kit::tokens::BUTTON_RADIUS)
                    .icon(if maximized { ui::mirai_icon("minimize").size(ui::kit::tokens::ICON) } else { ui::mirai_icon("expand") }.text_color(cx.theme().muted_foreground))
                    .tooltip(if maximized { "Restore" } else { "Maximize" })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dock_maximized(cx))),
            )
    }
}
