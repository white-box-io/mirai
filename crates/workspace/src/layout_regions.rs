//! The VS Code style regions around the editor: the side bar on the left (one view at a time, picked in the
//! activity bar), the bottom panel under the editor (terminals and Problems as tabs) and the chat panel on the right.

use claude_panel::LeaderTab;
use gpui_kit::component::button::{Button, ButtonVariants as _};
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
}

impl SideView {
    pub(crate) fn key(self) -> &'static str {
        match self {
            SideView::Threads => "threads",
            SideView::Explorer => "explorer",
            SideView::Search => "search",
            SideView::Git => "git",
        }
    }

    pub(crate) fn from_key(key: &str) -> SideView {
        [SideView::Threads, SideView::Explorer, SideView::Search, SideView::Git].into_iter().find(|view| view.key() == key).unwrap_or_default()
    }
}

/// The bottom panel's tab in front: a terminal (which one is `bottom_terminal`) or Problems.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum BottomTab {
    #[default]
    Terminal,
    Problems,
}

impl BottomTab {
    pub(crate) fn key(self) -> &'static str {
        match self {
            BottomTab::Terminal => "terminal",
            BottomTab::Problems => "problems",
        }
    }

    pub(crate) fn from_key(key: &str) -> BottomTab {
        if key == "problems" { BottomTab::Problems } else { BottomTab::Terminal }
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

    fn terminal_tabs(&self) -> Vec<DockTab> {
        self.dock.tabs.iter().filter(|tab| tab.pane == DockPane::Terminal).copied().collect()
    }

    /// The terminal the bottom panel shows: the one picked last, else the first.
    pub(crate) fn bottom_terminal_id(&self) -> Option<u32> {
        let tabs = self.terminal_tabs();
        tabs.iter().find(|tab| tab.id == self.bottom_terminal).or(tabs.first()).map(|tab| tab.id)
    }

    pub(crate) fn terminal_in_front(&self) -> bool {
        self.bottom_open && self.bottom_tab == BottomTab::Terminal
    }

    /// Shows the terminal tab `id` in the bottom panel.
    pub(crate) fn show_bottom_terminal(&mut self, id: u32, cx: &mut Context<Self>) {
        self.bottom_open = true;
        self.bottom_tab = BottomTab::Terminal;
        self.bottom_terminal = id;
        self.terminal_panel(id).update(cx, |panel, cx| panel.show_tab(LeaderTab::Terminal, cx));
        self.save_layout_now();
        cx.notify();
    }

    /// Ctrl+J: shows or hides the bottom panel, on the tab it had. A terminal is made when there is none.
    pub(crate) fn toggle_bottom_panel(&mut self, cx: &mut Context<Self>) {
        if self.bottom_open {
            self.bottom_open = false;
            agent::sounds::play(agent::sounds::Sound::PanelClose);
            self.save_layout_now();
            cx.notify();
            return;
        }
        agent::sounds::play(agent::sounds::Sound::PanelOpen);
        match (self.bottom_tab, self.bottom_terminal_id()) {
            (BottomTab::Problems, _) => self.set_problems_open(true, cx),
            (BottomTab::Terminal, Some(id)) => self.show_bottom_terminal(id, cx),
            (BottomTab::Terminal, None) => self.add_dock_pane(DockPane::Terminal, cx),
        }
    }

    /// The activity bar's terminal button: opens the terminal, or hides the panel when a terminal is in front.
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
    pub(crate) fn with_bottom_panel(&mut self, above: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        if !self.bottom_open {
            return above;
        }
        let height = if self.problems_height > 0.0 { px(self.problems_height) } else { BOTTOM_DEFAULT_HEIGHT };
        v_resizable("mirai-bottom-layout")
            .on_resize(cx.listener(|this, state: &Entity<ResizableState>, _, cx| this.remember_bottom_height(state, cx)))
            .child(resizable_panel().child(above))
            .child(resizable_panel().size(height).size_range(BOTTOM_HEIGHT_RANGE).child(self.render_bottom_panel(cx)))
            .into_any_element()
    }

    fn render_bottom_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let terminal = self.bottom_terminal_id().filter(|_| self.bottom_tab == BottomTab::Terminal);
        let body = match terminal {
            Some(id) => {
                let server_notice = self.render_server_notice(cx).map(|notice| div().absolute().left_0().right_0().bottom_0().child(notice));
                div().relative().size_full().child(self.terminal_panel(id)).children(server_notice).into_any_element()
            }
            None if self.bottom_tab == BottomTab::Terminal => {
                div().size_full().flex().items_center().justify_center().child(ui::muted_row("No terminal open. Use + to start one.", cx)).into_any_element()
            }
            None => self.render_problems_list(cx),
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
        let mut tabs: Vec<AnyElement> = terminals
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
                            .rounded(ui::kit::tokens::BUTTON_RADIUS)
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
        let (errors, warnings) = self.editor_pane.read(cx).problem_counts();
        let problems_label = if errors + warnings == 0 { "Problems".to_string() } else { format!("Problems · {}", errors + warnings) };
        tabs.push(
            self.bottom_tab_button("bottom-problems".into(), "warning", problems_label, self.bottom_tab == BottomTab::Problems, cx)
                .on_click(cx.listener(|this, _, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::TabSwitch);
                    this.set_problems_open(true, cx);
                }))
                .into_any_element(),
        );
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
                    .rounded(ui::kit::tokens::BUTTON_RADIUS)
                    .icon(ui::mirai_icon("plus").text_color(muted))
                    .tooltip("New terminal")
                    .on_click(cx.listener(|this, _, _, cx| this.add_dock_pane(DockPane::Terminal, cx))),
            )
            .child(
                Button::new("bottom-close")
                    .ghost()
                    .with_size(px(28.))
                    .rounded(ui::kit::tokens::BUTTON_RADIUS)
                    .icon(ui::mirai_icon("close").text_color(muted))
                    .tooltip_with_action("Hide panel", &ToggleClaudePanel, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_bottom_panel(cx))),
            )
    }
}
