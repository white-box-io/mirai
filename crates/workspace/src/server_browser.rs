//! The server drawer (like VS Code's SFTP explorer): the linked server's folders as a tree that loads each
//! folder only when opened, and instant search over an index of the project's code file names.
//! One connection stays open while the drawer is; only visible rows are drawn. Read-only on the server.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::Connection;
use office::server_browse::{self, ServerItem, ServerSession};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use crate::drawer::{loading_note, state_note};
use crate::fuzzy::fuzzy_match;
use crate::settings_kit::CONTROL_HEIGHT;
use crate::{MiraiWindow, NoticeExt as _};

const SHEET_WIDTH: Pixels = px(420.);
const MAX_RESULTS: usize = 200;
const INDENT: f32 = 14.;

pub(crate) enum ServerBrowserEvent {
    DownloadFile(PathBuf),
    DownloadFolder(PathBuf),
}

enum Index {
    Building,
    Ready { files: Arc<Vec<String>>, built: SystemTime },
    Failed(String),
}

/// One drawn line: a tree entry, or a search result (depth 0, full path as its name).
struct Row {
    path: String,
    name: String,
    depth: usize,
    is_folder: bool,
    open: bool,
    loading: bool,
    exists_locally: bool,
}

pub(crate) struct ServerBrowser {
    connection: Connection,
    search: Entity<InputState>,
    session: Option<Arc<ServerSession>>,
    connect_error: Option<String>,
    /// Folder → what is inside it, for every folder listed since the drawer opened.
    children: HashMap<String, Vec<ServerItem>>,
    open_folders: HashSet<String>,
    loading: HashSet<String>,
    code_only: bool,
    index: Index,
    query: String,
    results: Vec<String>,
    /// Each search gets a number; an older search that finishes late is dropped.
    search_generation: u64,
    /// The row Up/Down moved to; Enter opens it.
    highlighted: Option<usize>,
    rows: Vec<Row>,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<ServerBrowserEvent> for ServerBrowser {}

impl ServerBrowser {
    fn new(connection: Connection, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search code files by name"));
        let subscription = cx.subscribe(&search, |this, input, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                this.run_search(input.read(cx).value().to_string(), cx);
            }
        });
        let mut browser = Self {
            connection,
            search,
            session: None,
            connect_error: None,
            children: HashMap::new(),
            open_folders: HashSet::new(),
            loading: HashSet::from([String::new()]),
            code_only: true,
            index: Index::Building,
            query: String::new(),
            results: Vec::new(),
            search_generation: 0,
            highlighted: None,
            rows: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            _subscription: subscription,
        };
        browser.connect(cx);
        browser
    }

    /// Logs in once, lists the root, then loads the saved index (or builds one when there is none).
    fn connect(&mut self, cx: &mut Context<Self>) {
        let connection = self.connection.clone();
        let work = cx.background_executor().spawn(async move { server_browse::connect(&connection) });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            this.update(cx, |browser, cx| {
                match outcome {
                    Ok(session) => {
                        browser.session = Some(session);
                        browser.load_folder(String::new(), cx);
                        browser.load_index(cx);
                    }
                    Err(error) => {
                        browser.connect_error = Some(format!("{error:#}"));
                        browser.loading.clear();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else { return };
        self.loading.insert(folder.clone());
        self.rebuild_rows();
        let listed = folder.clone();
        let work = cx.background_executor().spawn(async move { session.list(&listed) });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            this.update(cx, |browser, cx| {
                browser.loading.remove(&folder);
                match outcome {
                    Ok(items) => {
                        browser.children.insert(folder, items);
                    }
                    Err(error) => {
                        browser.open_folders.remove(&folder);
                        browser.connect_error = Some(format!("{error:#}"));
                    }
                }
                browser.rebuild_rows();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_index(&mut self, cx: &mut Context<Self>) {
        let connection = self.connection.clone();
        let work = cx.background_executor().spawn(async move { server_browse::load_index(&connection) });
        cx.spawn(async move |this, cx| {
            let saved = work.await;
            this.update(cx, |browser, cx| match saved {
                Some((files, built)) => {
                    browser.index = Index::Ready { files: Arc::new(files), built };
                    browser.run_search(browser.query.clone(), cx);
                    cx.notify();
                }
                None => browser.build_index(cx),
            })
            .ok();
        })
        .detach();
    }

    fn build_index(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else { return };
        self.index = Index::Building;
        cx.notify();
        let work = cx.background_executor().spawn(async move { session.build_index() });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            this.update(cx, |browser, cx| {
                browser.index = match outcome {
                    Ok(files) => Index::Ready { files: Arc::new(files), built: SystemTime::now() },
                    Err(error) => Index::Failed(format!("{error:#}")),
                };
                browser.run_search(browser.query.clone(), cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Rebuilds the index and lists every open folder again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.children.clear();
        self.connect_error = None;
        self.build_index(cx);
        let mut folders: Vec<String> = self.open_folders.iter().cloned().collect();
        folders.push(String::new());
        for folder in folders {
            self.load_folder(folder, cx);
        }
    }

    fn run_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.query = query.trim().to_string();
        self.search_generation += 1;
        let Index::Ready { files, .. } = &self.index else {
            self.rebuild_rows();
            cx.notify();
            return;
        };
        if self.query.is_empty() {
            self.results.clear();
            self.rebuild_rows();
            cx.notify();
            return;
        }
        let (files, query, generation) = (files.clone(), self.query.clone(), self.search_generation);
        let work = cx.background_executor().spawn(async move { best_matches(&files, &query) });
        cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |browser, cx| {
                if browser.search_generation != generation {
                    return;
                }
                browser.results = found;
                browser.rebuild_rows();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// From a search result: clear the search and open the tree down to `folder`.
    fn reveal_folder(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        self.run_search(String::new(), cx);
        let mut current = String::new();
        for part in folder.split('/') {
            current = if current.is_empty() { part.to_string() } else { format!("{current}/{part}") };
            self.open_folders.insert(current.clone());
            if !self.children.contains_key(&current) {
                self.load_folder(current.clone(), cx);
            }
        }
        self.rebuild_rows();
        cx.notify();
    }

    fn toggle_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        if self.open_folders.remove(&folder) {
            self.rebuild_rows();
            cx.notify();
            return;
        }
        self.open_folders.insert(folder.clone());
        if self.children.contains_key(&folder) {
            self.rebuild_rows();
            cx.notify();
        } else {
            self.load_folder(folder, cx);
        }
    }

    /// The flat list the drawer draws. Disk checks for "local" happen here, once, not on every frame.
    fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        if self.query.is_empty() {
            self.push_folder_rows("", 0, &mut rows);
        } else {
            for (folder, files) in group_by_folder(&self.results) {
                let depth = if folder.is_empty() { 0 } else { 1 };
                if !folder.is_empty() {
                    rows.push(Row { path: folder.to_string(), name: folder.to_string(), depth: 0, is_folder: true, open: true, loading: false, exists_locally: false });
                }
                for path in files {
                    let name = path.rsplit('/').next().unwrap_or(path).to_string();
                    rows.push(Row { path: path.clone(), name, depth, is_folder: false, open: false, loading: false, exists_locally: self.connection.local_path(path).exists() });
                }
            }
        }
        self.highlighted = self.highlighted.filter(|&index| index < rows.len());
        self.rows = rows;
    }

    fn push_folder_rows(&self, folder: &str, depth: usize, rows: &mut Vec<Row>) {
        let Some(items) = self.children.get(folder) else { return };
        for item in items.iter().filter(|item| item.is_folder || !self.code_only || !server_browse::is_media(&item.path)) {
            let open = item.is_folder && self.open_folders.contains(&item.path);
            rows.push(Row {
                path: item.path.clone(),
                name: item.path.rsplit('/').next().unwrap_or(&item.path).to_string(),
                depth,
                is_folder: item.is_folder,
                open,
                loading: self.loading.contains(&item.path),
                exists_locally: !item.is_folder && self.connection.local_path(&item.path).exists(),
            });
            if open {
                self.push_folder_rows(&item.path, depth + 1, rows);
            }
        }
    }

    fn address(&self) -> String {
        format!("{}@{}:{}", self.connection.user, self.connection.host, self.connection.remote_root)
    }

    fn index_status(&self) -> String {
        match &self.index {
            Index::Building => "Indexing code files…".into(),
            Index::Failed(error) => format!("Index failed: {error}"),
            Index::Ready { files, built } => {
                let age = built.elapsed().map(|elapsed| crate::sidebar::relative_time(elapsed.as_secs())).unwrap_or_default();
                format!("{} code files indexed · {age}", files.len())
            }
        }
    }

}

mod rows;
/// The best fuzzy matches by name, at most 200.
fn best_matches(files: &[String], query: &str) -> Vec<String> {
    let mut scored: Vec<(i32, &String)> = files.iter().filter_map(|path| fuzzy_match(path, query).map(|found| (found.score, path))).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.len().cmp(&b.1.len())));
    scored.into_iter().take(MAX_RESULTS).map(|(_, path)| path.clone()).collect()
}

/// Results under their folder, folders in order of their best match.
fn group_by_folder(results: &[String]) -> Vec<(&str, Vec<&String>)> {
    let mut groups: Vec<(&str, Vec<&String>)> = Vec::new();
    for path in results {
        let folder = path.rsplit_once('/').map(|(folder, _)| folder).unwrap_or("");
        match groups.iter_mut().find(|(name, _)| *name == folder) {
            Some((_, files)) => files.push(path),
            None => groups.push((folder, vec![path])),
        }
    }
    groups
}

impl Render for ServerBrowser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ::theme::palette(cx);
        let message = self.empty_message();
        let count = self.rows.len();
        let body = match message.filter(|_| count == 0) {
            Some(message) => self.render_message(message, cx),
            None => div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(uniform_list("server-rows", count, cx.processor(|this, range, _, cx| this.render_rows(range, cx))).track_scroll(&self.scroll).size_full())
                .vertical_scrollbar(&self.scroll)
                .into_any_element(),
        };
        let error_line = self.connect_error.clone().filter(|_| count > 0);
        v_flex()
            .size_full()
            .gap_2()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.on_key(event, window, cx)))
            .child(
                div()
                    .id("server-address")
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .text_color(palette.text_muted)
                    .truncate()
                    .child(self.address())
                    .tooltip({
                        let address = self.address();
                        move |window, cx| gpui_kit::component::tooltip::Tooltip::new(address.clone()).build(window, cx)
                    }),
            )
            .child(Input::new(&self.search))
            .child(self.render_toolbar(cx))
            .when_some(error_line, |column, line| column.child(div().p_2().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.red).child(line)))
            .child(body)
    }
}

impl ServerBrowser {
    fn render_message(&self, message: String, cx: &mut Context<Self>) -> AnyElement {
        if self.connect_error.is_some() {
            let retry = Button::new("server-retry").outline().h(CONTROL_HEIGHT).label("Retry").on_click(cx.listener(|this, _, _, cx| {
                this.connect_error = None;
                this.loading.insert(String::new());
                this.connect(cx);
                cx.notify();
            }));
            return state_note("warning", message, Some(retry.into_any_element()), cx).into_any_element();
        }
        if self.loading.contains("") {
            return loading_note(message, cx).into_any_element();
        }
        state_note("folder", message, None, cx).into_any_element()
    }
}

impl MiraiWindow {
    /// The server icon in the file tree: opens the drawer for the project's linked server.
    pub(crate) fn open_server_browser(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = office::connection_for(&root.to_string_lossy()) else {
            self.hub.read_notice("This folder is not linked to a server".to_string());
            cx.notify();
            return;
        };
        let title = format!("Server · {}", connection.name);
        let browser = cx.new(|cx| ServerBrowser::new(connection, window, cx));
        cx.subscribe_in(&browser, window, |this, _, event: &ServerBrowserEvent, window, cx| match event {
            ServerBrowserEvent::DownloadFile(path) => this.download_and_open(path.clone(), window, cx),
            ServerBrowserEvent::DownloadFolder(path) => this.download_folder(path.clone(), window, cx),
        })
        .detach();
        window.open_sheet(cx, move |sheet, _, _| sheet.title(title.clone()).size(SHEET_WIDTH).child(browser.clone()));
    }
}
