//! The Extensions page: search Zed's registry or Open VSX (VS Code extensions), install and uninstall.
//! The VS Code side lives in `extensions_view/vscode.rs`.
//! State and actions live here; `extensions_view/render.rs` draws the page.

mod reload;
mod render;
mod vscode;

use anyhow::Result;
use extensions::{Manifest, RegistryEntry, extensions_root, install_extension, installed_manifests, search_registry, uninstall_extension};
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

/// Which registry the page shows.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    Zed,
    VsCode,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    All,
    Installed,
}

enum Results {
    Loading,
    Ready(Vec<RegistryEntry>),
    Failed(String),
}

#[derive(Clone, Copy)]
enum Change {
    Install,
    Uninstall,
}

pub(crate) struct ExtensionsView {
    search: Entity<InputState>,
    source: Source,
    vscode: vscode::VsCodeState,
    tab: Tab,
    results: Results,
    installed: Vec<Manifest>,
    busy: HashSet<String>,
    notice: Option<String>,
    request: u64,
    started: bool,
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
        Self { search, source: Source::Zed, vscode: vscode::VsCodeState::default(), tab: Tab::All, results: Results::Loading, installed: Vec::new(), busy: HashSet::new(), notice: None, request: 0, started: false, page: 0, _subscriptions: vec![subscription] }
    }

    pub(crate) fn shown(&mut self, cx: &mut Context<Self>) {
        self.reload_installed(cx);
        self.reload_vscode_installed(cx);
        let started = match self.source {
            Source::Zed => std::mem::replace(&mut self.started, true),
            Source::VsCode => self.vscode.started,
        };
        if !started {
            self.start_search(Duration::ZERO, cx);
        }
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    fn start_search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        if self.source == Source::VsCode {
            return self.start_vscode_search(delay, cx);
        }
        self.request += 1;
        self.page = 0;
        self.results = Results::Loading;
        let (request, query) = (self.request, self.query(cx));
        cx.notify();
        cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let current = this.update(cx, |this, _| this.request == request).unwrap_or(false);
            if !current {
                return;
            }
            let answer = cx.background_executor().spawn(async move { search_registry(&query) }).await;
            this.update(cx, |this, cx| this.finish_search(request, answer, cx)).ok();
        })
        .detach();
    }

    fn finish_search(&mut self, request: u64, answer: Result<Vec<RegistryEntry>>, cx: &mut Context<Self>) {
        if request != self.request {
            return;
        }
        self.results = match answer {
            Ok(entries) => Results::Ready(entries),
            Err(error) => Results::Failed(format!("{error:#}")),
        };
        cx.notify();
    }

    fn reload_installed(&mut self, cx: &mut Context<Self>) {
        let Some(root) = extensions_root() else { return };
        cx.spawn(async move |this, cx| {
            let manifests = cx.background_executor().spawn(async move { installed_manifests(&root) }).await;
            this.update(cx, |this, cx| {
                this.installed = manifests;
                cx.notify();
            })
            .ok();
        })
        .detach();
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

    fn install(&mut self, id: String, cx: &mut Context<Self>) {
        self.run_change(id, Change::Install, cx);
    }

    fn uninstall(&mut self, id: String, cx: &mut Context<Self>) {
        self.run_change(id, Change::Uninstall, cx);
    }

    fn run_change(&mut self, id: String, change: Change, cx: &mut Context<Self>) {
        let Some(root) = extensions_root() else {
            self.notice = Some("Could not find your home folder.".to_string());
            cx.notify();
            return;
        };
        self.busy.insert(id.clone());
        self.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let job_id = id.clone();
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    match change {
                        Change::Install => install_extension(&root, &job_id),
                        Change::Uninstall => uninstall_extension(&root, &job_id),
                    }
                    .map(|()| installed_manifests(&root))
                })
                .await;
            this.update(cx, |this, cx| this.finish_change(id, change, outcome, cx)).ok();
        })
        .detach();
    }

    fn finish_change(&mut self, id: String, change: Change, outcome: Result<Vec<Manifest>>, cx: &mut Context<Self>) {
        self.busy.remove(&id);
        match outcome {
            Ok(manifests) => {
                self.installed = manifests;
                self.notice = Some(self.success_notice(&id, &change));
                if matches!(change, Change::Install) {
                    reload::load_extension_themes(&id, cx);
                }
                crate::settings_view::refresh_icon_theme_names();
                cx.refresh_windows();
            }
            Err(error) => self.notice = Some(format!("Could not change {id}: {error:#}")),
        }
        cx.notify();
    }

    fn success_notice(&self, id: &str, change: &Change) -> String {
        let manifest = self.installed.iter().find(|manifest| manifest.id == id);
        let needs_restart = manifest.is_some_and(|manifest| manifest.provides().iter().any(|kind| matches!(kind.as_str(), "languages" | "grammars" | "language-servers")));
        match change {
            Change::Install if needs_restart => "Installed. Restart Mirai to load new languages.".to_string(),
            Change::Install => format!("Installed {id}."),
            Change::Uninstall => format!("Removed {id}. Restart Mirai to drop its themes from the picker."),
        }
    }

    fn is_installed(&self, id: &str) -> bool {
        self.installed.iter().any(|manifest| manifest.id == id)
    }
}
