//! The Extensions page, laid out like VS Code's: the list on the left (search, Installed, then the marketplace),
//! the selected extension's editor on the right (header, buttons, Details / Features / Changelog, Installation and
//! Marketplace facts). Extensions come from Open VSX.
//! State is here; `vscode.rs` searches and installs, `loading.rs` fetches details, README and icons, `list.rs` and
//! `row.rs` draw the list, `detail.rs` and `detail_side.rs` the editor.

mod detail;
mod detail_side;
mod list;
mod loading;
mod row;
mod render;
mod vscode;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use crate::{MiraiWindow, Page};

const SEARCH_DELAY: Duration = Duration::from_millis(300);
/// Marketplace rows drawn at first; "Show more" adds this many again.
const PAGE_SIZE: usize = 40;

/// Asks the window to leave the Extensions page.
pub(crate) struct CloseExtensions;

impl EventEmitter<CloseExtensions> for ExtensionsView {}

/// Asks the window to show the Extensions page: a row in the side bar list was picked.
pub(crate) struct ShowExtensionDetail;

impl EventEmitter<ShowExtensionDetail> for ExtensionsView {}

/// The tabs of the extension editor.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum DetailTab {
    #[default]
    Details,
    Features,
    Changelog,
}

/// What is known of the selected extension; filled in as fetches come back.
#[derive(Default)]
pub(crate) struct Detail {
    pub id: String,
    pub tab: DetailTab,
    pub market: Option<Result<vscode_ext::Details, String>>,
    pub readme: Option<String>,
    pub changelog: Option<String>,
    pub features: Option<Vec<vscode_ext::FeatureGroup>>,
    pub size: Option<u64>,
}

pub(crate) struct ExtensionsView {
    search: Entity<InputState>,
    vscode: vscode::VsCodeState,
    busy: HashSet<String>,
    notice: Option<String>,
    /// How many marketplace rows show.
    shown: usize,
    selected: Option<Detail>,
    /// Icons on disk by lowercase id; `None` while a download runs or after it failed.
    icons: HashMap<String, Option<PathBuf>>,
    /// Newer versions on Open VSX of installed extensions, by lowercase id.
    updates: HashMap<String, String>,
    installed_open: bool,
    market_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl MiraiWindow {
    /// Ctrl+Shift+X: the Extensions view in the side bar, with its search box focused.
    pub(crate) fn open_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_side_view(crate::layout_regions::SideView::Extensions, cx);
        self.focus_extensions(window, cx);
    }

    /// "Browse extensions" in the activity bar's Extensions menu: shows or hides the Extensions view.
    pub(crate) fn toggle_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_side_view(crate::layout_regions::SideView::Extensions, cx);
        if self.side_view_shown(crate::layout_regions::SideView::Extensions) {
            self.focus_extensions(window, cx);
        }
    }

    /// The page with the selected extension's editor.
    pub(crate) fn show_extension_detail(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Extensions;
        cx.notify();
    }

    fn focus_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.extensions.update(cx, |extensions, cx| extensions.shown(cx));
        let search_focus = self.extensions.read(cx).search.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| window.focus(&search_focus, cx));
        cx.notify();
    }
}

impl ExtensionsView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search Extensions in Open VSX"));
        let subscription = cx.subscribe_in(&search, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.start_search(SEARCH_DELAY, cx);
            }
        });
        Self {
            search,
            vscode: vscode::VsCodeState::default(),
            busy: HashSet::new(),
            notice: None,
            shown: PAGE_SIZE,
            selected: None,
            icons: HashMap::new(),
            updates: HashMap::new(),
            installed_open: true,
            market_open: true,
            _subscriptions: vec![subscription],
        }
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

    fn show_more(&mut self, cx: &mut Context<Self>) {
        self.shown += PAGE_SIZE;
        cx.notify();
    }

    /// Opens extension `id` in the editor on the right.
    pub(crate) fn select(&mut self, id: String, cx: &mut Context<Self>) {
        cx.emit(ShowExtensionDetail);
        if self.selected.as_ref().is_some_and(|detail| detail.id.eq_ignore_ascii_case(&id)) {
            return;
        }
        self.selected = Some(Detail { id: id.clone(), ..Detail::default() });
        self.load_detail(id, cx);
        cx.notify();
    }

    fn set_detail_tab(&mut self, tab: DetailTab, cx: &mut Context<Self>) {
        if let Some(detail) = &mut self.selected {
            detail.tab = tab;
            if tab == DetailTab::Changelog && detail.changelog.is_none() {
                let id = detail.id.clone();
                self.load_changelog(id, cx);
            }
        }
        cx.notify();
    }

    fn installed(&self, id: &str) -> Option<&vscode_ext::InstalledExtension> {
        self.vscode.installed.iter().find(|extension| extension.has_id(id))
    }
}
