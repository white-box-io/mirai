//! The VS Code style regions around the editor: the side bar on the left (one view at a time, picked in the
//! activity bar), the bottom panel under the editor (terminals only, as tabs) and the chat panel on the right.

use claude_panel::LeaderTab;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::resizable::{ResizableState, resizable_panel, v_resizable};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::dock_tabs::{DockPane, DockTab};
use crate::keymap::{KEY_CONTEXT, ToggleClaudePanel};

const BOTTOM_DEFAULT_HEIGHT: Pixels = px(240.);
const BOTTOM_HEIGHT_RANGE: std::ops::Range<Pixels> = px(120.)..px(900.);
const BOTTOM_STRIP_HEIGHT: Pixels = px(32.);

/// What the left side bar shows. Each has one button in the activity bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum SideView {
    #[default]
    Threads,
    Explorer,
    Search,
    Git,
    Problems,
    Testing,
    Debug,
    /// The Extensions list, like VS Code's; the picked extension opens as a page.
    Extensions,
    /// A view container an extension contributed, by its index in `ExtHost::contributions`.
    Extension(u16),
}

impl SideView {
    pub(crate) fn key(self) -> &'static str {
        match self {
            SideView::Threads => "threads",
            SideView::Explorer => "explorer",
            SideView::Search => "search",
            SideView::Git => "git",
            SideView::Problems => "problems",
            SideView::Testing => "testing",
            SideView::Debug => "debug",
            SideView::Extensions => "extensions",
            // Not restored: the extension may not be there next start.
            SideView::Extension(_) => "threads",
        }
    }

    pub(crate) fn from_key(key: &str) -> SideView {
        [SideView::Threads, SideView::Explorer, SideView::Search, SideView::Git, SideView::Problems, SideView::Testing, SideView::Debug, SideView::Extensions].into_iter().find(|view| view.key() == key).unwrap_or_default()
    }
}

/// The bottom panel's tab in front. It holds only terminals now (which one is `bottom_terminal`);
/// Problems moved to the side bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum BottomTab {
    #[default]
    Terminal,
    /// An extension view container moved to the bottom panel, by its index.
    Extension(u16),
}

impl BottomTab {
    pub(crate) fn key(self) -> &'static str {
        match self {
            // An extension tab is not restored: the extension may not be there next start.
            BottomTab::Terminal | BottomTab::Extension(_) => "terminal",
        }
    }
}

impl MiraiWindow {
    // Side bar

    /// An activity bar button: shows `view`, or hides the side bar when `view` is already shown.
    pub(crate) fn toggle_side_view(&mut self, view: SideView, cx: &mut Context<Self>) {
        if self.show_sidebar && self.side_view == view {
            self.show_sidebar = false;
            agent::sounds::play(agent::sounds::Sound::PanelClose);
        } else {
            if !self.show_sidebar {
                agent::sounds::play(agent::sounds::Sound::PanelOpen);
            }
            self.show_sidebar = true;
            self.side_view = view;
        }
        self.save_layout_now();
        self.sync_dock(cx);
    }

    /// Shows `view` in the side bar and leaves it open.
    pub(crate) fn show_side_view(&mut self, view: SideView, cx: &mut Context<Self>) {
        self.show_sidebar = true;
        self.side_view = view;
        self.save_layout_now();
        self.sync_dock(cx);
    }

    pub(crate) fn side_view_shown(&self, view: SideView) -> bool {
        self.show_sidebar && self.side_view == view
    }

    pub(crate) fn render_side_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.side_view {
            SideView::Threads => self.render_sidebar(window, cx).into_any_element(),
            SideView::Explorer => div().size_full().child(self.project_panel.clone()).into_any_element(),
            SideView::Search => div().size_full().child(self.search_panel.clone()).into_any_element(),
            SideView::Git => div().size_full().child(self.git_panel.clone()).into_any_element(),
            SideView::Problems => self.render_problems_list(cx),
            SideView::Testing => {
                self.ensure_testing_discovered(cx);
                self.render_testing_list(cx)
            }
            SideView::Debug => {
                let state = window.use_keyed_state("debug-view-state", cx, |window, cx| crate::debugger::view::DebugViewState::new(window, cx));
                self.render_debug_view(&state, cx)
            }
            SideView::Extensions => self.extensions.update(cx, |extensions, cx| extensions.render_list(cx)),
            SideView::Extension(index) => self.render_ext_container(index, window, cx),
        }
    }

    // Chat panel

    pub(crate) fn show_chat(&mut self, cx: &mut Context<Self>) {
        if !self.chat_open {
            self.chat_open = true;
            self.save_layout_now();
        }
        cx.notify();
    }

    pub(crate) fn on_toggle_chat_panel(&mut self, _: &crate::keymap::ToggleChatPanel, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_chat(cx);
    }

    pub(crate) fn toggle_chat(&mut self, cx: &mut Context<Self>) {
        self.chat_open = !self.chat_open;
        agent::sounds::play(if self.chat_open { agent::sounds::Sound::PanelOpen } else { agent::sounds::Sound::PanelClose });
        self.save_layout_now();
        cx.notify();
    }

    // Bottom panel

    /// The open project's terminal tabs. Other projects' terminals keep running, hidden, until you come back.
    fn terminal_tabs(&self) -> Vec<DockTab> {
        let project = crate::project_focus::normalize_folder(&self.project_root);
        self.dock.tabs.iter().filter(|tab| tab.pane == DockPane::Terminal && self.terminal_projects.get(&tab.id) == Some(&project)).copied().collect()
    }

    /// The terminal the bottom panel shows: the one this project showed last, else the first of the project's.
    pub(crate) fn bottom_terminal_id(&self) -> Option<u32> {
        let tabs = self.terminal_tabs();
        let remembered = self.project_focus.last_terminal.get(&crate::project_focus::normalize_folder(&self.project_root)).copied().unwrap_or(self.bottom_terminal);
        tabs.iter().find(|tab| tab.id == remembered).or(tabs.first()).map(|tab| tab.id)
    }

    /// Every frame: while the bottom panel is open, the open project has a terminal. It covers the first
    /// start and switching to a project that has none yet, so the panel never sits empty.
    pub(crate) fn ensure_bottom_terminal(&mut self, cx: &mut Context<Self>) {
        if self.bottom_open && self.bottom_tab == BottomTab::Terminal && self.terminal_tabs().is_empty() {
            self.add_dock_pane(DockPane::Terminal, cx);
        }
    }

    pub(crate) fn terminal_in_front(&self) -> bool {
        self.bottom_open && self.bottom_tab == BottomTab::Terminal
    }

    /// Shows the terminal tab `id` in the bottom panel.
    pub(crate) fn show_bottom_terminal(&mut self, id: u32, cx: &mut Context<Self>) {
        self.bottom_open = true;
        self.bottom_tab = BottomTab::Terminal;
        self.bottom_terminal = id;
        self.project_focus.last_terminal.insert(crate::project_focus::normalize_folder(&self.project_root), id);
        self.terminal_panel(id).update(cx, |panel, cx| panel.show_tab(LeaderTab::Terminal, cx));
        self.save_layout_now();
        cx.notify();
    }

    /// The shell menu on the bottom row: a new terminal tab running that shell.
    pub(crate) fn open_bottom_shell(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.add_dock_pane(DockPane::Terminal, cx);
        let Some(id) = self.dock.tabs.iter().rev().find(|tab| tab.pane == DockPane::Terminal).map(|tab| tab.id) else { return };
        self.terminal_panel(id).update(cx, |panel, cx| panel.open_shell_by_key(key, window, cx));
    }

    /// Ctrl+J and the title bar's bottom panel button: shows or hides the bottom panel. The open project gets a
    /// terminal in its folder when it has none.
    pub(crate) fn toggle_bottom_panel(&mut self, cx: &mut Context<Self>) {
        if self.bottom_open {
            self.bottom_open = false;
            agent::sounds::play(agent::sounds::Sound::PanelClose);
            self.save_layout_now();
            cx.notify();
            return;
        }
        agent::sounds::play(agent::sounds::Sound::PanelOpen);
        match self.bottom_terminal_id() {
            Some(id) => self.show_bottom_terminal(id, cx),
            None => self.add_dock_pane(DockPane::Terminal, cx),
        }
    }

    /// The title bar menu's Terminal item: opens the terminal, or hides the panel when a terminal is in front.
    pub(crate) fn toggle_bottom_terminal(&mut self, cx: &mut Context<Self>) {
        if self.terminal_in_front() {
            self.bottom_open = false;
            agent::sounds::play(agent::sounds::Sound::PanelClose);
            self.save_layout_now();
            cx.notify();
            return;
        }
        if !self.bottom_open {
            agent::sounds::play(agent::sounds::Sound::PanelOpen);
        }
        match self.bottom_terminal_id() {
            Some(id) => self.show_bottom_terminal(id, cx),
            None => self.add_dock_pane(DockPane::Terminal, cx),
        }
    }

    fn remember_bottom_height(&mut self, state: &Entity<ResizableState>, cx: &mut Context<Self>) {
        let Some(height) = state.read(cx).sizes().get(1).map(|size| f32::from(*size)) else { return };
        self.problems_height = height;
        self.layout_unsaved = true;
        self.schedule_layout_save(cx);
    }

    /// The middle area with the bottom panel under it while it is open.
    pub(crate) fn with_bottom_panel(&mut self, above: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.bottom_open {
            return above;
        }
        let height = if self.problems_height > 0.0 { px(self.problems_height) } else { BOTTOM_DEFAULT_HEIGHT };
        v_resizable("mirai-bottom-layout")
            .on_resize(cx.listener(|this, state: &Entity<ResizableState>, _, cx| this.remember_bottom_height(state, cx)))
            .child(resizable_panel().child(above))
            .child(resizable_panel().size(height).size_range(BOTTOM_HEIGHT_RANGE).child(self.render_bottom_panel(window, cx)))
            .into_any_element()
    }

    fn render_bottom_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let terminal = self.bottom_terminal_id().filter(|_| self.bottom_tab == BottomTab::Terminal);
        let body = match (self.bottom_tab, terminal) {
            (BottomTab::Extension(index), _) => self.render_ext_container(index, window, cx),
            (_, Some(id)) => {
                let server_notice = self.render_server_notice(cx).map(|notice| div().absolute().left_0().right_0().bottom_0().child(notice));
                div().relative().size_full().child(self.terminal_panel(id)).children(server_notice).into_any_element()
            }
            (_, None) => div().size_full().flex().items_center().justify_center().child(ui::muted_row("No terminal open. Use + to start one.", cx)).into_any_element(),
        };
        v_flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .bg(theme.background)
            .border_t_1()
            .border_color(theme.border)
            .child(self.render_bottom_strip(cx))
            .child(div().flex_1().min_h_0().w_full().overflow_hidden().child(body))
            .into_any_element()
    }

    fn bottom_tab_button(&self, id: ElementId, icon: &'static str, label: String, active: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let color = if active { ui::kit::tokens::foreground(cx) } else { cx.theme().muted_foreground };
        h_flex()
            .id(id)
            .h(px(26.))
            .flex_none()
            .px_2()
            .gap_1p5()
            .items_center()
            .cursor_pointer()
            .text_size(ui::synara::ui_size(cx))
            .text_color(color)
            .when(active, |tab| tab.bg(ui::kit::tokens::sidebar_selected(cx)))
            .child(ui::mirai_icon(icon).text_color(color))
            .child(div().max_w(px(160.)).truncate().child(label))
    }

    fn render_bottom_strip(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let shown_terminal = self.bottom_terminal_id().filter(|_| self.bottom_tab == BottomTab::Terminal);
        let terminals = self.terminal_tabs();
        let many = terminals.len() > 1;
        let tabs: Vec<AnyElement> = terminals
            .iter()
            .map(|tab| {
                let id = tab.id;
                let label = if many { format!("Terminal {}", tab.number) } else { "Terminal".to_string() };
                self.bottom_tab_button(ElementId::Name(format!("bottom-terminal-{id}").into()), "terminal", label, shown_terminal == Some(id), cx)
                    .pr_1()
                    .child(
                        Button::new(ElementId::Name(format!("bottom-terminal-close-{id}").into()))
                            .ghost()
                            .with_size(px(20.))
                            .rounded(ui::kit::tokens::button_radius())
                            .icon(ui::mirai_icon("close").text_color(muted))
                            .tooltip("Close terminal")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(index) = this.dock.tabs.iter().position(|tab| tab.pane == DockPane::Terminal && tab.id == id) {
                                    this.close_dock_tab(index, cx);
                                }
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        agent::sounds::play(agent::sounds::Sound::TabSwitch);
                        this.show_bottom_terminal(id, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let mut tabs = tabs;
        for (index, container) in self.ext_containers(cx) {
            let index = index as u16;
            if self.ext_place(index, cx) != crate::ext_places::ExtPlace::Bottom {
                continue;
            }
            let active = self.bottom_tab == BottomTab::Extension(index);
            tabs.push(
                self.bottom_tab_button(ElementId::Name(format!("bottom-ext-{index}").into()), "extensions", container.title.clone(), active, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        agent::sounds::play(agent::sounds::Sound::TabSwitch);
                        this.bottom_tab = BottomTab::Extension(index);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let shells = claude_panel::shell_choices();
        let view = cx.entity();
        h_flex()
            .h(BOTTOM_STRIP_HEIGHT)
            .w_full()
            .flex_none()
            .px_1()
            .gap_0p5()
            .items_center()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(h_flex().id("bottom-tabs").flex_1().min_w_0().gap_0p5().overflow_x_scroll().children(tabs))
            .child(
                Button::new("bottom-new-terminal")
                    .ghost()
                    .with_size(px(28.))
                    .rounded(ui::kit::tokens::button_radius())
                    .icon(ui::mirai_icon("plus").text_color(muted))
                    .tooltip("New terminal")
                    .on_click(cx.listener(|this, _, _, cx| this.add_dock_pane(DockPane::Terminal, cx))),
            )
            .child(
                Button::new("bottom-shells")
                    .ghost()
                    .with_size(px(28.))
                    .rounded(ui::kit::tokens::button_radius())
                    .icon(ui::mirai_icon("chevron-down").text_color(muted))
                    .tooltip("New terminal with a shell")
                    .dropdown_menu(move |menu, _, _| {
                        let mut menu = menu;
                        for (key, label) in shells.clone() {
                            let view = view.clone();
                            menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| this.open_bottom_shell(&key, window, cx))));
                        }
                        ui::picker_menu(menu)
                    }),
            )
            .child(
                Button::new("bottom-close")
                    .ghost()
                    .with_size(px(28.))
                    .rounded(ui::kit::tokens::button_radius())
                    .icon(ui::mirai_icon("close").text_color(muted))
                    .tooltip_with_action("Hide panel", &ToggleClaudePanel, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_bottom_panel(cx))),
            )
    }
}
