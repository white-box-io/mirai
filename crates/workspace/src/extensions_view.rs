//! The Extensions page: search Open VSX (VS Code extensions), install and uninstall.
//! Search and install live in `extensions_view/vscode.rs`; state is here; `extensions_view/render.rs` draws the page.

mod render;
mod vscode;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use std::collections::HashSet;
use std::time::Duration;

use crate::{MiraiWindow, Page};

const SEARCH_DELAY: Duration = Duration::from_millis(300);
/// Rows drawn per page; the registry has thousands, drawing them all made the page lag.
const PAGE_SIZE: usize = 40;

/// Asks the window to leave the Extensions page.
pub(crate) struct CloseExtensions;

impl EventEmitter<CloseExtensions> for ExtensionsView {}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    All,
    Installed,
}

pub(crate) struct ExtensionsView {
    search: Entity<InputState>,
    vscode: vscode::VsCodeState,
    tab: Tab,
    busy: HashSet<String>,
    notice: Option<String>,
    page: usize,
    _subscriptions: Vec<Subscription>,
}

impl MiraiWindow {
    pub(crate) fn open_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::Extensions;
        self.extensions.update(cx, |extensions, cx| extensions.shown(cx));
        let search_focus = self.extensions.read(cx).search.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| window.focus(&search_focus, cx));
        cx.notify();
    }
}

impl ExtensionsView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search extensions"));
        let subscription = cx.subscribe_in(&search, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.start_search(SEARCH_DELAY, cx);
            }
        });
        Self { search, vscode: vscode::VsCodeState::default(), tab: Tab::All, busy: HashSet::new(), notice: None, page: 0, _subscriptions: vec![subscription] }
    }

    pub(crate) fn shown(&mut self, cx: &mut Context<Self>) {
        self.reload_vscode_installed(cx);
        if !self.vscode.started {
            self.start_search(Duration::ZERO, cx);
        }
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.page = 0;
        cx.notify();
    }

    fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }
}
