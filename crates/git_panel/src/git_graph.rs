//! The Git tab in the editor area, after Adar: branches, remotes, tags and stashes on the left, the commit
//! graph with coloured lanes in the middle (uncommitted work on top, search by message, author or SHA), and
//! the chosen commit's details and files on the right. Clicking a file opens its diff.

mod data;
mod lanes;
mod paint;
mod side_panes;

use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::small_icon_button;

use crate::GitPanelEvent;
use crate::panel_pieces::{CONTROL_HEIGHT, loading_note, meta_text, state_note};
use data::{CommitDetail, GraphData};
use lanes::GraphRow;
use paint::{avatar, graph_cell, lane_color, ref_chip};

/// The made-up hash of the uncommitted work row.
const WIP: &str = "__wip__";
const ROW_HEIGHT: Pixels = px(28.);
const TOOLBAR_HEIGHT: Pixels = px(38.);

pub struct GitGraph {
    root: Option<PathBuf>,
    data: Option<GraphData>,
    /// One entry per graph row: None is the uncommitted work, Some(index) a commit in `data.commits`.
    entries: Vec<Option<usize>>,
    rows: Vec<GraphRow>,
    width: usize,
    /// Rows shown, as indexes into `entries` (all of them unless a search is typed).
    shown: Vec<usize>,
    loaded: bool,
    loading: bool,
    selected: Option<String>,
    detail: Option<CommitDetail>,
    detail_loading: bool,
    search: Entity<InputState>,
    query: String,
    scroll: UniformListScrollHandle,
    load_task: Option<Task<()>>,
    detail_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<GitPanelEvent> for GitGraph {}

impl GitGraph {
    pub fn new(root: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search message, author or SHA"));
        let subscription = cx.subscribe(&search, |this, search, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.query = search.read(cx).value().trim().to_lowercase();
                this.filter();
                cx.notify();
            }
        });
        Self {
            root: root.filter(|folder| folder.is_dir()),
            data: None,
            entries: Vec::new(),
            rows: Vec::new(),
            width: 0,
            shown: Vec::new(),
            loaded: false,
            loading: false,
            selected: None,
            detail: None,
            detail_loading: false,
            search,
            query: String::new(),
            scroll: UniformListScrollHandle::new(),
            load_task: None,
            detail_task: None,
            _subscriptions: vec![subscription],
        }
    }

    pub fn set_root(&mut self, root: impl Into<PathBuf>, cx: &mut Context<Self>) {
        let root: PathBuf = root.into();
        if self.root.as_deref() == Some(root.as_path()) {
            return;
        }
        self.root = Some(root).filter(|folder| folder.is_dir());
        self.data = None;
        self.entries.clear();
        self.rows.clear();
        self.shown.clear();
        self.selected = None;
        self.detail = None;
        self.loaded = false;
        self.loading = false;
        self.load_task = None;
        cx.notify();
    }

    /// Read the repository again the next time the tab is drawn.
    pub fn mark_stale(&mut self, cx: &mut Context<Self>) {
        self.loaded = false;
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(root) = self.root.clone() else {
            self.loaded = true;
            cx.notify();
            return;
        };
        self.loading = true;
        cx.notify();
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let looked_at = root.clone();
            let data = cx.background_executor().spawn(async move { data::read_graph(&root) }).await;
            let _ = this.update(cx, |graph, cx| graph.apply(&looked_at, data, cx));
        }));
    }

    fn apply(&mut self, looked_at: &Path, data: Option<GraphData>, cx: &mut Context<Self>) {
        if self.root.as_deref() != Some(looked_at) {
            return;
        }
        self.loading = false;
        self.loaded = true;
        self.entries.clear();
        self.rows.clear();
        self.width = 0;
        if let Some(data) = &data {
            let show_wip = data.changed > 0 && data.head.is_some();
            let wip_parents: Vec<String> = data.head.iter().cloned().collect();
            let items = show_wip.then_some((WIP, wip_parents.as_slice())).into_iter().chain(data.commits.iter().map(|commit| (commit.hash.as_str(), commit.parents.as_slice())));
            (self.rows, self.width) = lanes::layout(items);
            self.entries = show_wip.then_some(None).into_iter().chain((0..data.commits.len()).map(Some)).collect();
            let still_there = self.selected.as_deref().is_some_and(|hash| (hash == WIP && show_wip) || data.commits.iter().any(|commit| commit.hash == hash));
            if !still_there {
                self.selected = None;
                self.detail = None;
            }
        }
        self.data = data;
        self.filter();
        cx.notify();
    }

    fn filter(&mut self) {
        let Some(data) = &self.data else {
            self.shown.clear();
            return;
        };
        let query = self.query.as_str();
        self.shown = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| match entry {
                None => query.is_empty(),
                Some(index) => {
                    let commit = &data.commits[*index];
                    query.is_empty() || commit.hash.starts_with(query) || commit.summary.to_lowercase().contains(query) || commit.author.to_lowercase().contains(query) || commit.email.to_lowercase().contains(query)
                }
            })
            .map(|(position, _)| position)
            .collect();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |input, cx| input.set_value("", window, cx));
        self.query.clear();
        self.filter();
        cx.notify();
    }

    fn entry_hash(&self, entry: Option<usize>) -> Option<&str> {
        match entry {
            None => Some(WIP),
            Some(index) => self.data.as_ref().and_then(|data| data.commits.get(index)).map(|commit| commit.hash.as_str()),
        }
    }

    fn select(&mut self, hash: String, cx: &mut Context<Self>) {
        if self.selected.as_deref() == Some(hash.as_str()) {
            return;
        }
        self.selected = Some(hash.clone());
        self.detail = None;
        self.detail_task = None;
        if hash == WIP {
            self.detail_loading = false;
            cx.notify();
            return;
        }
        let Some(top) = self.data.as_ref().map(|data| data.top.clone()) else { return };
        self.detail_loading = true;
        cx.notify();
        self.detail_task = Some(cx.spawn(async move |this, cx| {
            let wanted = hash.clone();
            let detail = cx.background_executor().spawn(async move { data::read_detail(&top, &hash) }).await;
            let _ = this.update(cx, |graph, cx| {
                if graph.selected.as_deref() == Some(wanted.as_str()) {
                    graph.detail = detail;
                    graph.detail_loading = false;
                    cx.notify();
                }
            });
        }));
    }

    /// From the left list: pick the commit a branch, tag or stash points at and scroll to it.
    fn jump_to(&mut self, hash: String, cx: &mut Context<Self>) {
        let position = self.shown.iter().position(|entry| self.entry_hash(self.entries[*entry]) == Some(hash.as_str()));
        if let Some(position) = position {
            self.scroll.scroll_to_item(position, ScrollStrategy::Center);
        }
        self.select(hash, cx);
    }

    fn show_diff(&mut self, hash: String, path: String, cx: &mut Context<Self>) {
        let Some(top) = self.data.as_ref().map(|data| data.top.clone()) else { return };
        let title = format!("{path}  {}", short_hash(&hash));
        cx.spawn(async move |this, cx| {
            let rows = cx.background_executor().spawn(async move { crate::git_ops::commit_diff(&top, &hash, &path) }).await;
            let _ = this.update(cx, |_, cx| cx.emit(GitPanelEvent::ShowDiff { title, rows }));
        })
        .detach();
    }
}

fn short_hash(hash: &str) -> String {
    hash.chars().take(7).collect()
}

impl GitGraph {
    fn render_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        range.filter_map(|position| self.shown.get(position).map(|entry| self.render_row(position, *entry, cx))).collect()
    }

    fn render_row(&self, position: usize, entry: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let searching = !self.query.is_empty();
        let now = data::now_seconds();
        let graph_row = self.rows.get(entry).cloned();
        let lane = graph_row.as_ref().map_or(palette.accent, |row| lane_color(row.color));
        let commit = self.entries[entry].and_then(|index| self.data.as_ref().and_then(|data| data.commits.get(index)));
        let hash = self.entry_hash(self.entries[entry]).unwrap_or_default().to_string();
        let selected = self.selected.as_deref() == Some(hash.as_str());
        let row_bg = if selected { palette.active } else { palette.panel };
        let row = h_flex()
            .id(("git-graph-row", position))
            .h(ROW_HEIGHT)
            .w_full()
            .pr_3()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .text_size(ui::kit::tokens::text_ui(cx))
            .rounded(ui::kit::tokens::radius_md())
            .bg(row_bg)
            .when(selected, |row| row.font_weight(FontWeight::MEDIUM))
            .when(!selected, |row| row.hover(move |style| style.bg(palette.hover)))
            .when_some(graph_row.filter(|_| !searching), |row, graph_row| row.child(graph_cell(graph_row, self.width, commit.is_none(), row_bg)))
            .when(searching, |row| row.pl_3())
            .on_click(cx.listener(move |this, _, _, cx| this.select(hash.clone(), cx)));
        let Some(commit) = commit else {
            let changed = self.data.as_ref().map_or(0, |data| data.changed);
            return row
                .child(div().flex_none().font_family(theme::CODE_FONT).text_color(palette.text_muted).child("// WIP"))
                .child(div().flex_1().min_w_0().truncate().text_color(palette.text_muted).child(format!("{changed} uncommitted file{}", if changed == 1 { "" } else { "s" })))
                .into_any_element();
        };
        let chips: Vec<AnyElement> = commit.refs.iter().take(3).map(|label| ref_chip(label, lane, cx).into_any_element()).collect();
        let more = commit.refs.len().saturating_sub(3);
        row.children(chips)
            .when(more > 0, |row| row.child(meta_text(format!("+{more}"), cx)))
            .child(div().flex_1().min_w_0().truncate().text_color(palette.text).child(commit.summary.clone()))
            .child(avatar(&commit.author, &commit.email, px(18.)))
            .child(div().flex_none().w(px(110.)).truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(commit.author.clone()))
            .child(div().flex_none().w(px(36.)).text_size(ui::kit::tokens::text_ui_sm(cx)).text_right().text_color(palette.text_muted).child(data::short_age(now - commit.time)))
            .child(meta_text(short_hash(&commit.hash), cx).w(px(58.)))
            .into_any_element()
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let count = self.data.as_ref().map_or(0, |data| data.commits.len());
        h_flex()
            .flex_none()
            .h(TOOLBAR_HEIGHT)
            .pl_2()
            .pr(px(6.))
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(div().w(px(280.)).child(Input::new(&self.search).h(CONTROL_HEIGHT).cleanable(true).prefix(ui::mirai_icon("search").size(px(14.)))))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(if self.query.is_empty() {
                format!("{count} commits")
            } else {
                format!("{} of {count} commits", self.shown.iter().filter(|entry| self.entries[**entry].is_some()).count())
            }))
            .when(self.loading, |bar| bar.child(ui::spinner(palette.text_muted)))
            .child(small_icon_button("git-graph-refresh", "refresh", cx).tooltip("Read the repository again").on_click(cx.listener(|this, _, _, cx| this.refresh(cx))))
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.shown.is_empty() {
            return if self.query.is_empty() {
                let refresh = Button::new("git-graph-empty-refresh").outline().h(CONTROL_HEIGHT).label("Refresh").on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
                state_note("commit", "No commits yet", Some(refresh.into_any_element()), cx).into_any_element()
            } else {
                let clear = Button::new("git-graph-clear-search").outline().h(CONTROL_HEIGHT).label("Clear search").on_click(cx.listener(|this, _, window, cx| this.clear_search(window, cx)));
                state_note("search", "No commits match this search", Some(clear.into_any_element()), cx).into_any_element()
            };
        }
        let list = uniform_list("git-graph-rows", self.shown.len(), cx.processor(|this, range: Range<usize>, _, cx| this.render_rows(range, cx))).track_scroll(&self.scroll).size_full();
        div().relative().size_full().px(px(6.)).child(list).vertical_scrollbar(&self.scroll).into_any_element()
    }
}

impl Render for GitGraph {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.loaded && !self.loading {
            self.refresh(cx);
        }
        let root = h_flex().size_full().bg(theme::palette(cx).panel);
        if self.root.is_none() {
            return root.child(state_note("folder", "Open a project folder to see its git history.", None, cx)).into_any_element();
        }
        if !self.loaded {
            return root.child(loading_note("Reading the history…", cx)).into_any_element();
        }
        if self.data.is_none() {
            let retry = Button::new("git-graph-retry").outline().h(CONTROL_HEIGHT).label("Read again").on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
            let line = "Not a git repository. Initialise git from Source control to start a history.";
            return root.child(state_note("branch", line, Some(retry.into_any_element()), cx)).into_any_element();
        }
        let middle = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.render_toolbar(cx))
            .child(div().flex_1().min_h_0().child(self.render_list(cx)));
        root.child(self.render_refs(cx)).child(middle).child(self.render_detail(cx)).into_any_element()
    }
}
