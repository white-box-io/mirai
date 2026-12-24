//! The Git tab in the editor area, after Adar: branches, remotes, tags and stashes on the left, the commit
//! graph with coloured lanes in the middle (uncommitted work on top, search by message, author or SHA), and
//! the chosen commit's details and files on the right. Clicking a file opens its diff.

mod data;
mod lanes;

use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::GitPanelEvent;
use crate::changes_view::{line_counts_label, split_path};
use data::{CommitDetail, GraphData, RefKind, RefLabel};
use lanes::{GraphRow, Segment};

/// The made-up hash of the uncommitted work row.
const WIP: &str = "__wip__";
const ROW_HEIGHT: Pixels = px(28.);
const LANE_WIDTH: f32 = 14.;
const GRAPH_PADDING: f32 = 6.;
/// Lanes past this are cut off so a busy repository leaves room for the text.
const MAX_LANES: usize = 12;
const DOT_RADIUS: f32 = 4.;
const LINE_WIDTH: f32 = 1.6;
const LEFT_WIDTH: Pixels = px(230.);
const RIGHT_WIDTH: Pixels = px(340.);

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

fn lane_color(index: usize) -> Hsla {
    const HUES: [f32; 8] = [0.58, 0.38, 0.08, 0.78, 0.0, 0.5, 0.14, 0.9];
    hsla(HUES[index % HUES.len()], 0.62, 0.56, 1.)
}

/// A steady colour per author, from their email.
fn person_color(email: &str) -> Hsla {
    let hash = email.bytes().fold(2_166_136_261u32, |hash, byte| (hash ^ byte as u32).wrapping_mul(16_777_619));
    hsla((hash % 360) as f32 / 360., 0.45, 0.48, 1.)
}

fn avatar(name: &str, email: &str, size: Pixels) -> Div {
    div()
        .flex_none()
        .size(size)
        .rounded_full()
        .bg(person_color(email))
        .flex()
        .items_center()
        .justify_center()
        .text_size(size * 0.45)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui_kit::white())
        .child(data::initials(name))
}

fn lane_x(left: Pixels, lane: usize) -> Pixels {
    left + px(GRAPH_PADDING + LANE_WIDTH * lane as f32 + LANE_WIDTH / 2.)
}

fn graph_width(lanes: usize) -> Pixels {
    px(GRAPH_PADDING * 2. + LANE_WIDTH * lanes.clamp(1, MAX_LANES) as f32)
}

fn paint_line(window: &mut Window, from: Point<Pixels>, to: Point<Pixels>, color: Hsla) {
    let mut builder = PathBuilder::stroke(px(LINE_WIDTH));
    builder.move_to(from);
    if from.x == to.x {
        builder.line_to(to);
    } else {
        let middle = (from.y + to.y) / 2.;
        builder.cubic_bezier_to(to, point(from.x, middle), point(to.x, middle));
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn circle_points(center: Point<Pixels>, radius: f32) -> Vec<Point<Pixels>> {
    const STEPS: usize = 20;
    (0..STEPS)
        .map(|step| {
            let angle = std::f32::consts::TAU * step as f32 / STEPS as f32;
            point(center.x + px(radius * angle.cos()), center.y + px(radius * angle.sin()))
        })
        .collect()
}

/// One row's slice of the graph: lines in, through and out, then the dot on top.
fn graph_cell(row: GraphRow, lanes: usize, hollow: bool, background: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let left = bounds.left();
            let (top, bottom) = (bounds.top(), bounds.bottom());
            let middle = bounds.center().y;
            let visible = |lane: usize| lane < MAX_LANES;
            for segment in &row.segments {
                match *segment {
                    Segment::Through { lane, color } if visible(lane) => paint_line(window, point(lane_x(left, lane), top), point(lane_x(left, lane), bottom), lane_color(color)),
                    Segment::In { from, color } if visible(from) => paint_line(window, point(lane_x(left, from), top), point(lane_x(left, row.lane.min(MAX_LANES - 1)), middle), lane_color(color)),
                    Segment::Out { to, color } if visible(to) => paint_line(window, point(lane_x(left, row.lane.min(MAX_LANES - 1)), middle), point(lane_x(left, to), bottom), lane_color(color)),
                    _ => {}
                }
            }
            let center = point(lane_x(left, row.lane.min(MAX_LANES - 1)), middle);
            let color = lane_color(row.color);
            let mut dot = PathBuilder::fill();
            dot.add_polygon(&circle_points(center, DOT_RADIUS + 1.), true);
            if let Ok(path) = dot.build() {
                window.paint_path(path, background);
            }
            let mut ring = if hollow { PathBuilder::stroke(px(1.5)) } else { PathBuilder::fill() };
            ring.add_polygon(&circle_points(center, DOT_RADIUS), true);
            if let Ok(path) = ring.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .w(graph_width(lanes))
    .h_full()
}

fn ref_chip(label: &RefLabel, lane: Hsla, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (fill, text) = match label.kind {
        RefKind::Head => (lane, theme.background),
        RefKind::Local => (lane.opacity(0.18), lane),
        RefKind::Remote => (theme.muted_foreground.opacity(0.14), theme.muted_foreground),
        RefKind::Tag => (hsla(0.12, 0.7, 0.5, 0.18), hsla(0.12, 0.75, 0.5, 1.)),
    };
    h_flex()
        .flex_none()
        .max_w(px(160.))
        .h(px(18.))
        .px_1p5()
        .gap_1()
        .items_center()
        .rounded(ui::kit::tokens::radius_md())
        .bg(fill)
        .text_color(text)
        .text_xs()
        .when(matches!(label.kind, RefKind::Head | RefKind::Local), |chip| chip.child(ui::mirai_icon("branch").size(px(11.)).text_color(text)))
        .child(div().truncate().child(label.name.clone()))
}

impl GitGraph {
    fn render_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        range.filter_map(|position| self.shown.get(position).map(|entry| self.render_row(position, *entry, cx))).collect()
    }

    fn render_row(&self, position: usize, entry: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let searching = !self.query.is_empty();
        let now = data::now_seconds();
        let graph_row = self.rows.get(entry).cloned();
        let lane = graph_row.as_ref().map_or(theme.primary, |row| lane_color(row.color));
        let commit = self.entries[entry].and_then(|index| self.data.as_ref().and_then(|data| data.commits.get(index)));
        let hash = self.entry_hash(self.entries[entry]).unwrap_or_default().to_string();
        let selected = self.selected.as_deref() == Some(hash.as_str());
        let row_bg = if selected { theme.primary.opacity(0.16) } else { theme.background };
        let row = h_flex()
            .id(("git-graph-row", position))
            .h(ROW_HEIGHT)
            .w_full()
            .pr_3()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .text_sm()
            .bg(row_bg)
            .when(!selected, |row| row.hover(|style| style.bg(theme.foreground.opacity(0.05))))
            .when_some(graph_row.filter(|_| !searching), |row, graph_row| row.child(graph_cell(graph_row, self.width, commit.is_none(), row_bg)))
            .when(searching, |row| row.pl_3())
            .on_click(cx.listener(move |this, _, _, cx| this.select(hash.clone(), cx)));
        let Some(commit) = commit else {
            let changed = self.data.as_ref().map_or(0, |data| data.changed);
            return row
                .child(div().flex_none().font_family(theme::CODE_FONT).text_color(theme.muted_foreground).child("// WIP"))
                .child(div().flex_1().min_w_0().truncate().text_color(theme.muted_foreground).child(format!("{changed} uncommitted file{}", if changed == 1 { "" } else { "s" })))
                .into_any_element();
        };
        let chips: Vec<AnyElement> = commit.refs.iter().take(3).map(|label| ref_chip(label, lane, cx).into_any_element()).collect();
        let more = commit.refs.len().saturating_sub(3);
        row.children(chips)
            .when(more > 0, |row| row.child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(format!("+{more}"))))
            .child(div().flex_1().min_w_0().truncate().text_color(theme.foreground).child(commit.summary.clone()))
            .child(avatar(&commit.author, &commit.email, px(18.)))
            .child(div().flex_none().w(px(110.)).truncate().text_xs().text_color(theme.muted_foreground).child(commit.author.clone()))
            .child(div().flex_none().w(px(36.)).text_xs().text_right().text_color(theme.muted_foreground).child(data::short_age(now - commit.time)))
            .child(div().flex_none().w(px(58.)).text_xs().font_family(theme::CODE_FONT).text_color(theme.muted_foreground).child(short_hash(&commit.hash)))
            .into_any_element()
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let count = self.data.as_ref().map_or(0, |data| data.commits.len());
        h_flex()
            .flex_none()
            .h(theme::sizes::PANEL_HEADER_HEIGHT)
            .pl_2()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(div().w(px(280.)).child(Input::new(&self.search).small().cleanable(true).prefix(ui::mirai_icon("search").size(px(14.)))))
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(if self.query.is_empty() {
                format!("{count} commits")
            } else {
                format!("{} of {count} commits", self.shown.iter().filter(|entry| self.entries[**entry].is_some()).count())
            }))
            .when(self.loading, |bar| bar.child(ui::spinner(theme.muted_foreground)))
            .child(
                Button::new("git-graph-refresh")
                    .ghost()
                    .with_size(theme::sizes::PANEL_HEADER_HEIGHT)
                    .icon(ui::mirai_icon("refresh"))
                    .tooltip("Read the repository again")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
    }

    fn render_refs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut list = v_flex().id("git-graph-refs").flex_1().min_h_0().overflow_y_scroll().pb_2();
        if let Some(data) = &self.data {
            let groups: [(&str, &[RefKind]); 3] = [("Branches", &[RefKind::Head, RefKind::Local]), ("Remotes", &[RefKind::Remote]), ("Tags", &[RefKind::Tag])];
            for (title, kinds) in groups {
                let entries: Vec<_> = data.refs.iter().filter(|entry| kinds.contains(&entry.kind)).collect();
                if entries.is_empty() {
                    continue;
                }
                list = list.child(section_title(title, entries.len(), cx));
                for (index, entry) in entries.into_iter().enumerate() {
                    let hash = entry.hash.clone();
                    let current = entry.kind == RefKind::Head;
                    let selected = self.selected.as_deref() == Some(entry.hash.as_str());
                    list = list.child(
                        h_flex()
                            .id(SharedString::from(format!("git-ref-{title}-{index}")))
                            .h(px(26.))
                            .px_3()
                            .gap_2()
                            .items_center()
                            .cursor_pointer()
                            .text_sm()
                            .when(selected, |row| row.bg(theme.primary.opacity(0.12)))
                            .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                            .child(ui::mirai_icon(if entry.kind == RefKind::Tag { "commit" } else { "branch" }).size(px(14.)).text_color(if current { theme.primary } else { theme.muted_foreground }))
                            .child(div().flex_1().min_w_0().truncate().when(current, |name| name.font_weight(FontWeight::SEMIBOLD)).text_color(theme.foreground).child(entry.name.clone()))
                            .when(entry.ahead > 0, |row| row.child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(format!("\u{2191}{}", entry.ahead))))
                            .when(entry.behind > 0, |row| row.child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(format!("\u{2193}{}", entry.behind))))
                            .when(entry.gone, |row| row.child(div().flex_none().text_xs().text_color(theme.muted_foreground).child("gone")))
                            .on_click(cx.listener(move |this, _, _, cx| this.jump_to(hash.clone(), cx))),
                    );
                }
            }
            if !data.stashes.is_empty() {
                list = list.child(section_title("Stashes", data.stashes.len(), cx));
                for (index, stash) in data.stashes.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .id(("git-stash", index))
                            .h(px(26.))
                            .px_3()
                            .gap_2()
                            .items_center()
                            .text_sm()
                            .child(div().flex_none().text_xs().font_family(theme::CODE_FONT).text_color(theme.muted_foreground).child(stash.name.clone()))
                            .child(div().flex_1().min_w_0().truncate().text_color(theme.foreground).child(stash.summary.clone())),
                    );
                }
            }
        }
        v_flex().flex_none().w(LEFT_WIDTH).h_full().border_r_1().border_color(theme.border).bg(theme.sidebar).child(list)
    }

    fn render_detail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let pane = v_flex().flex_none().w(RIGHT_WIDTH).h_full().border_l_1().border_color(theme.border).bg(theme.sidebar);
        let hint = |text: String| v_flex().flex_1().items_center().justify_center().p_4().child(div().text_xs().text_color(theme.muted_foreground).text_center().child(text));
        if self.selected.as_deref() == Some(WIP) {
            let changed = self.data.as_ref().map_or(0, |data| data.changed);
            return pane.child(hint(format!("{changed} uncommitted file{}. Open Source control to stage and commit.", if changed == 1 { "" } else { "s" }))).into_any_element();
        }
        if self.detail_loading {
            return pane.child(v_flex().flex_1().items_center().justify_center().child(ui::spinner(theme.muted_foreground))).into_any_element();
        }
        let Some(detail) = self.detail.clone() else {
            return pane.child(hint("Pick a commit to see its details and files.".to_string())).into_any_element();
        };
        let (summary, body) = match detail.message.split_once('\n') {
            Some((summary, body)) => (summary.trim().to_string(), body.trim().to_string()),
            None => (detail.message.clone(), String::new()),
        };
        let now = data::now_seconds();
        let files: Vec<AnyElement> = detail
            .files
            .iter()
            .enumerate()
            .map(|(index, (path, counts))| {
                let (name, folder) = split_path(path);
                let (hash, path) = (detail.hash.clone(), path.clone());
                h_flex()
                    .id(("git-graph-file", index))
                    .h(theme::sizes::ROW_HEIGHT)
                    .px_3()
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                    .child(ui::mirai_icon("diff").small().text_color(theme.info))
                    .child(div().flex_none().max_w_3_5().truncate().text_sm().text_color(theme.foreground).child(name.to_string()))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(folder.to_string()))
                    .child(line_counts_label(*counts, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_diff(hash.clone(), path.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        let meta = |label: &'static str, value: String, code: bool| {
            h_flex()
                .gap_2()
                .text_xs()
                .child(div().flex_none().w(px(64.)).text_color(theme.muted_foreground).child(label))
                .child(div().flex_1().min_w_0().truncate().text_color(theme.foreground).when(code, |value| value.font_family(theme::CODE_FONT)).child(value))
        };
        let parents = detail.parents.iter().map(|parent| short_hash(parent)).collect::<Vec<_>>().join("  ");
        let file_count = detail.files.len();
        let enter_id = ElementId::Name(format!("git-graph-detail-in-{}", detail.hash).into());
        pane.child(ui::motion::pane_enter(
            v_flex()
                .id("git-graph-detail")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    v_flex()
                        .p_3()
                        .gap_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(summary))
                        .when(!body.is_empty(), |card| card.child(v_flex().text_xs().text_color(theme.muted_foreground).children(body.lines().map(|line| div().min_h(px(14.)).child(line.to_string())))))
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(avatar(&detail.author, &detail.email, px(26.)))
                                .child(v_flex().min_w_0().child(div().text_sm().truncate().text_color(theme.foreground).child(detail.author.clone())).child(div().text_xs().truncate().text_color(theme.muted_foreground).child(detail.email.clone()))),
                        )
                        .child(meta("Date", data::long_age(now - detail.time), false))
                        .child(meta("Commit", short_hash(&detail.hash), true))
                        .when(!parents.is_empty(), |card| card.child(meta(if detail.parents.len() > 1 { "Parents" } else { "Parent" }, parents, true)))
                        .when(detail.committer != detail.author, |card| card.child(meta("Committer", detail.committer.clone(), false))),
                )
                .child(div().px_3().pt_2().pb_1().text_xs().text_color(theme.muted_foreground).child(format!("{file_count} changed file{}", if file_count == 1 { "" } else { "s" })))
                .children(files),
            enter_id,
        ))
        .into_any_element()
    }
}

fn section_title(title: &'static str, count: usize, cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .h(px(26.))
        .mt_1()
        .px_3()
        .gap_1p5()
        .items_center()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(muted)
        .child(title.to_uppercase())
        .child(div().text_color(muted.opacity(0.7)).child(count.to_string()))
}

impl Render for GitGraph {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        if !self.loaded && !self.loading {
            self.refresh(cx);
        }
        let root = h_flex().size_full().bg(theme.background);
        if self.root.is_none() {
            return root.child(v_flex().size_full().items_center().justify_center().child(ui::muted_row("Open a project folder to see its git history.", cx))).into_any_element();
        }
        if !self.loaded {
            return root.items_center().justify_center().child(ui::spinner(theme.muted_foreground)).into_any_element();
        }
        if self.data.is_none() {
            return root
                .child(
                    v_flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(ui::mirai_icon("branch").size_8().text_color(theme.muted_foreground))
                        .child(div().text_sm().child("Not a git repository"))
                        .child(div().text_xs().text_color(theme.muted_foreground).child("Initialise git from Source control to start a history.")),
                )
                .into_any_element();
        }
        let list = uniform_list("git-graph-rows", self.shown.len(), cx.processor(|this, range: Range<usize>, _, cx| this.render_rows(range, cx))).track_scroll(&self.scroll).size_full();
        let middle = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.render_toolbar(cx))
            .child(div().relative().flex_1().min_h_0().child(list).vertical_scrollbar(&self.scroll));
        root.child(self.render_refs(cx)).child(middle).child(self.render_detail(cx)).into_any_element()
    }
}
