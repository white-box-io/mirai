//! The work area's pane kinds and the editor area's strip: Editor | Browser | open pages ("+" menu, maximize).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;

const STRIP_HEIGHT: Pixels = px(32.);
/// The strip's end buttons fill its height (less the bottom border), so they sit flush with the panel edges.
const END_BUTTON: Pixels = px(31.);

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
            DockPane::Explorer => "Editor",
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
    pub(crate) fn render_dock_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let selected_fill = ui::kit::tokens::sidebar_selected(cx);
        // All browser tabs show as one "Browser" dock tab; the pane has its own tab strip.
        let browser_count = self.dock.tabs.iter().filter(|tab| tab.pane == DockPane::Browser).count();
        let first_browser = self.dock.tabs.iter().position(|tab| tab.pane == DockPane::Browser);
        let on_work_area = self.page == crate::Page::Thread;
        let browser_in_front = on_work_area && self.dock.active_pane() == Some(DockPane::Browser);
        // The editor first, then all browser tabs as one "Browser" tab (the browser pane has its own tab strip),
        // then the open pages.
        let editor_in_front = on_work_area && !browser_in_front;
        let editor_color = if editor_in_front { ui::kit::tokens::foreground(cx) } else { theme.muted_foreground };
        let editor_tab = h_flex()
            .id("dock-tab-editor")
            .h_full()
            .flex_none()
            .px_2()
            .gap_1p5()
            .items_center()
            .cursor_pointer()
            .text_size(ui::synara::ui_size(cx))
            .text_color(editor_color)
            .when(editor_in_front, |tab| tab.bg(selected_fill))
            .child(DockPane::Explorer.icon().text_color(editor_color))
            .child("Editor")
            .on_click(cx.listener(|this, _, _, cx| {
                agent::sounds::play(agent::sounds::Sound::TabSwitch);
                this.show_page(crate::Page::Thread, cx);
                this.open_dock_pane(DockPane::Explorer, cx);
            }))
            .into_any_element();
        let mut tabs: Vec<AnyElement> = vec![editor_tab];
        tabs.extend(self
            .dock
            .tabs
            .iter()
            .enumerate()
            .filter(|(index, tab)| tab.pane == DockPane::Browser && Some(*index) == first_browser)
            .map(|(index, tab)| {
                let pane = tab.pane;
                let label = if browser_count > 1 { format!("Browser · {browser_count}") } else { "Browser".to_string() };
                let active = browser_in_front;
                let color = if active { ui::kit::tokens::foreground(cx) } else { theme.muted_foreground };
                h_flex()
                    .id(("dock-tab", index))
                    .h_full()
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
                            .rounded(ui::kit::tokens::button_radius())
                            .icon(ui::mirai_icon("close").text_color(theme.muted_foreground))
                            .tooltip("Close all browser tabs")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_all_browser_tabs(cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_page(crate::Page::Thread, cx);
                        this.show_last_browser_tab(cx);
                    }))
                    .into_any_element()
            }));
        tabs.extend(self.render_page_tabs(cx));
        let view = cx.entity();
        let add_menu = Button::new("dock-add")
            .ghost()
            .with_size(END_BUTTON)
            .rounded(ui::kit::tokens::button_radius())
            .icon(ui::mirai_icon("new-thread").text_color(cx.theme().muted_foreground))
            .tooltip("New browser tab or terminal")
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu;
                for (pane, label) in [(DockPane::Browser, "New browser tab"), (DockPane::Terminal, "New terminal")] {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| view.update(cx, |this, cx| this.add_dock_pane(pane, cx))));
                }
                ui::picker_menu(menu)
            });
        let maximized = self.dock.maximized;
        h_flex()
            .h(STRIP_HEIGHT)
            .w_full()
            .flex_none()
            .items_center()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            // No padding at the ends: the first tab and the last button touch the panel edges.
            .child(h_flex().id("dock-tabs").h_full().flex_1().min_w_0().gap_0p5().overflow_x_scroll().children(tabs))
            .child(add_menu)
            .child(
                Button::new("dock-maximize")
                    .ghost()
                    .with_size(END_BUTTON)
                    .rounded(ui::kit::tokens::button_radius())
                    .icon(if maximized { ui::mirai_icon("minimize").size(ui::kit::tokens::ICON) } else { ui::mirai_icon("expand") }.text_color(cx.theme().muted_foreground))
                    .tooltip(if maximized { "Show side bar and chat" } else { "Maximize the editor area" })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dock_maximized(cx))),
            )
    }
}
