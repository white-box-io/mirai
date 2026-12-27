//! The bottom panel under the editor: the open project's terminals and the extension views moved there, as tabs.

use claude_panel::LeaderTab;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::resizable::{ResizableState, resizable_panel, v_resizable};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use ui::kit::shell::icon_button::small_icon_button;
use ui::kit::shell::tabs::{CloseTab, close_button, close_slot, small_tab_shell, tab_label};

use crate::MiraiWindow;
use crate::dock_tabs::{DockPane, DockTab};
use crate::keymap::{KEY_CONTEXT, ToggleClaudePanel};
use crate::layout_regions::BottomTab;

const BOTTOM_DEFAULT_HEIGHT: Pixels = px(230.);
const BOTTOM_HEIGHT_RANGE: std::ops::Range<Pixels> = px(120.)..px(900.);
const BOTTOM_STRIP_HEIGHT: Pixels = px(34.);

impl MiraiWindow {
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
        let palette = theme::palette(cx);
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
            .bg(palette.panel)
            .border_t_1()
            .border_color(palette.line)
            .child(self.render_bottom_strip(cx))
            .child(div().flex_1().min_h_0().w_full().overflow_hidden().child(body))
            .into_any_element()
    }

    fn render_bottom_terminal_tab(&self, tab: DockTab, label: String, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = tab.id;
        let theme = cx.theme().clone();
        let group = SharedString::from(format!("bottom-terminal-{id}"));
        let view = cx.entity();
        let on_close: CloseTab = Box::new(move |_, cx| {
            view.update(cx, |this, cx| {
                if let Some(index) = this.dock.tabs.iter().position(|tab| tab.pane == DockPane::Terminal && tab.id == id) {
                    this.close_dock_tab(index, cx);
                }
            });
        });
        let close = close_button(("bottom-terminal-close", id as usize), "Close terminal", &theme, on_close);
        small_tab_shell(group.clone(), active, cx)
            .group(group.clone())
            .child(ui::mirai_icon("terminal").text_color(theme::palette(cx).text_muted))
            .child(tab_label(label, false))
            .child(close_slot(close, active, group, &theme))
            .on_click(cx.listener(move |this, _, _, cx| {
                agent::sounds::play(agent::sounds::Sound::TabSwitch);
                this.show_bottom_terminal(id, cx);
            }))
            .into_any_element()
    }

    fn render_bottom_extension_tab(&self, index: u16, title: String, cx: &mut Context<Self>) -> AnyElement {
        let active = self.bottom_tab == BottomTab::Extension(index);
        small_tab_shell(SharedString::from(format!("bottom-ext-{index}")), active, cx)
            .child(ui::mirai_icon("extensions").text_color(theme::palette(cx).text_muted))
            .child(tab_label(title, false))
            .on_click(cx.listener(move |this, _, _, cx| {
                agent::sounds::play(agent::sounds::Sound::TabSwitch);
                this.bottom_tab = BottomTab::Extension(index);
                cx.notify();
            }))
            .into_any_element()
    }

    fn bottom_tabs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shown_terminal = self.bottom_terminal_id().filter(|_| self.bottom_tab == BottomTab::Terminal);
        let terminals = self.terminal_tabs();
        let many = terminals.len() > 1;
        let mut tabs: Vec<AnyElement> = terminals
            .into_iter()
            .map(|tab| {
                let label = if many { format!("Terminal {}", tab.number) } else { "Terminal".to_string() };
                self.render_bottom_terminal_tab(tab, label, shown_terminal == Some(tab.id), cx)
            })
            .collect();
        for (index, container) in self.ext_containers(cx) {
            let index = index as u16;
            if self.ext_place(index, cx) == crate::ext_places::ExtPlace::Bottom {
                tabs.push(self.render_bottom_extension_tab(index, container.title.clone(), cx));
            }
        }
        tabs
    }

    fn render_bottom_strip(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tabs = self.bottom_tabs(cx);
        let shown_terminal = self.bottom_terminal_id().filter(|_| self.bottom_tab == BottomTab::Terminal);
        let shells = claude_panel::shell_choices();
        let view = cx.entity();
        let shell_menu = small_icon_button("bottom-shells", "chevron-down", cx).tooltip("New terminal with a shell").dropdown_menu(move |menu, _, _| {
            let mut menu = menu;
            for (key, label) in shells.clone() {
                let view = view.clone();
                menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| this.open_bottom_shell(&key, window, cx))));
            }
            ui::picker_menu(menu)
        });
        let split = shown_terminal.map(|id| {
            small_icon_button("bottom-split", "split", cx)
                .tooltip("Split terminal (Ctrl+Shift+5)")
                .on_click(cx.listener(move |this, _, window, cx| this.terminal_panel(id).update(cx, |panel, cx| panel.split_terminal_right(window, cx))))
        });
        h_flex()
            .h(BOTTOM_STRIP_HEIGHT)
            .w_full()
            .flex_none()
            .px(px(6.))
            .gap(px(2.))
            .items_center()
            .child(h_flex().id("bottom-tabs").min_w_0().gap(px(2.)).overflow_x_scroll().children(tabs))
            .child(small_icon_button("bottom-new-terminal", "plus", cx).tooltip("New terminal").on_click(cx.listener(|this, _, _, cx| this.add_dock_pane(DockPane::Terminal, cx))))
            .child(shell_menu)
            .child(div().flex_1())
            .children(split)
            .child(
                small_icon_button("bottom-close", "close", cx)
                    .tooltip_with_action("Hide panel", &ToggleClaudePanel, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_bottom_panel(cx))),
            )
    }
}
