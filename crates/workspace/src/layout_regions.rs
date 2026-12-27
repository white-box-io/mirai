//! The VS Code style regions around the editor: the side bar on the left (one view at a time, picked in the
//! activity bar) and the chat panel on the right. The bottom panel is in `bottom_panel.rs`.

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::MiraiWindow;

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

    /// The row of view tabs, then the open view.
    pub(crate) fn render_side_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let view = self.render_side_view(window, cx);
        v_flex().size_full().min_w_0().child(self.render_side_tabs(cx)).child(div().flex_1().min_h_0().w_full().overflow_hidden().child(view)).into_any_element()
    }

    fn render_side_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
}
