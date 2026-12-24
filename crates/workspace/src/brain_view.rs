//! The Brain tab: the project brain in three views. Atlas is a treemap where each box is a folder or file
//! sized by its lines and coloured by its kind (or by today's agent activity); Live is the full feed of
//! agent reads and edits; Graph shows how the boxes of a folder use each other. Folders open on click,
//! files show their brain card on the right. It reads the brain every few seconds while it is on screen
//! and stops when it is not.

mod atlas;
mod graph;
mod layout;
mod live;
mod network;
mod palette;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use project_brain::map::{LiveEvent, MapFile, MapLink};

/// How often the tab reads the brain while it is shown.
const POLL: Duration = Duration::from_secs(3);
const RIGHT_WIDTH: Pixels = px(330.);
/// Rows in the side panel's short live list.
const SIDE_LIVE_ROWS: usize = 40;
/// Events the Live view keeps.
const LIVE_ROWS: usize = 400;
/// A box with an action newer than this gets the warm outline.
const JUST_NOW_MILLIS: i64 = 2 * 60 * 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Atlas,
    Live,
    Graph,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ColorBy {
    Kind,
    Activity,
}

pub enum BrainViewEvent {
    OpenFile(PathBuf),
}

struct Snapshot {
    project: PathBuf,
    files: Vec<MapFile>,
    live: Vec<LiveEvent>,
    /// Only read while the Graph view is shown.
    links: Option<Vec<MapLink>>,
    /// The card of the selected file, as the brain_file tool shows it.
    card: Option<(String, Option<String>)>,
}

pub struct BrainView {
    root: Option<PathBuf>,
    project: Option<PathBuf>,
    files: Vec<MapFile>,
    live: Vec<LiveEvent>,
    links: Vec<MapLink>,
    mode: Mode,
    color_by: ColorBy,
    /// The Live view shows only this agent's actions when set.
    agent_filter: Option<String>,
    /// The living graph: its physics, camera and pointer state.
    graph: graph::GraphState,
    /// The side panel (file card, busiest files, live list) is shown; remembered in preferences.
    side_open: bool,
    /// The folder shown, as a prefix: "" is the project, else it ends in '/'.
    folder: String,
    selected: Option<String>,
    card: Option<String>,
    error: Option<String>,
    loaded: bool,
    loading: bool,
    /// When the tab was last drawn; the poll stops reading once it is hidden.
    drawn_at: Option<Instant>,
    /// The map area's size from the last frame, so the boxes fit it.
    area: Rc<Cell<Size<Pixels>>>,
    load_task: Option<Task<()>>,
    _poll: Task<()>,
}

impl EventEmitter<BrainViewEvent> for BrainView {}

impl BrainView {
    pub fn new(root: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                if this.update(cx, |view, cx| view.poll(cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            root: root.filter(|folder| folder.is_dir()),
            project: None,
            files: Vec::new(),
            live: Vec::new(),
            links: Vec::new(),
            mode: Mode::Atlas,
            color_by: ColorBy::Kind,
            agent_filter: None,
            graph: graph::GraphState::default(),
            side_open: agent::context_prefs::brain_side_open(),
            folder: String::new(),
            selected: None,
            card: None,
            error: None,
            loaded: false,
            loading: false,
            drawn_at: None,
            area: Rc::new(Cell::new(size(px(0.), px(0.)))),
            load_task: None,
            _poll: poll,
        }
    }

    pub fn set_root(&mut self, root: impl Into<PathBuf>, cx: &mut Context<Self>) {
        let root: PathBuf = root.into();
        if self.root.as_deref() == Some(root.as_path()) {
            return;
        }
        self.root = Some(root).filter(|folder| folder.is_dir());
        self.project = None;
        self.files.clear();
        self.live.clear();
        self.links.clear();
        let scope = self.graph.scope;
        self.graph = graph::GraphState::default();
        self.graph.scope = scope;
        self.agent_filter = None;
        self.folder.clear();
        self.selected = None;
        self.card = None;
        self.error = None;
        self.loaded = false;
        self.loading = false;
        self.load_task = None;
        cx.notify();
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let shown = self.drawn_at.is_some_and(|drawn| drawn.elapsed() < POLL * 2);
        if shown && !self.loading {
            self.refresh(cx);
        }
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
        if !self.loaded {
            cx.notify();
        }
        let selected = self.selected.clone();
        let want_links = self.mode == Mode::Graph;
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let looked_at = root.clone();
            let result = cx.background_executor().spawn(async move { read_brain(&root, selected, want_links) }).await;
            let _ = this.update(cx, |view, cx| view.apply(&looked_at, result, cx));
        }));
    }

    fn apply(&mut self, looked_at: &Path, result: Result<Snapshot, String>, cx: &mut Context<Self>) {
        if self.root.as_deref() != Some(looked_at) {
            return;
        }
        self.loading = false;
        self.loaded = true;
        match result {
            Ok(snapshot) => {
                self.error = None;
                self.project = Some(snapshot.project);
                self.files = snapshot.files;
                self.live = snapshot.live;
                if let Some(links) = snapshot.links {
                    self.links = links;
                }
                if let Some((path, card)) = snapshot.card
                    && self.selected.as_deref() == Some(path.as_str())
                {
                    self.card = card;
                }
                if !self.folder.is_empty() && !self.files.iter().any(|file| file.path.starts_with(&self.folder)) {
                    self.folder.clear();
                }
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn open_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        self.folder = folder;
        self.graph.reset_view();
        cx.notify();
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.graph.reset_view();
        if mode == Mode::Graph && self.links.is_empty() {
            self.loading = false;
            self.load_task = None;
            self.refresh(cx);
        }
        cx.notify();
    }

    fn toggle_side(&mut self, cx: &mut Context<Self>) {
        self.side_open = !self.side_open;
        agent::context_prefs::set_brain_side_open(self.side_open);
        cx.notify();
    }

    fn select(&mut self, path: String, cx: &mut Context<Self>) {
        // A picked file shows its card, so the panel opens for it.
        if !self.side_open {
            self.toggle_side(cx);
        }
        if self.selected.as_deref() == Some(path.as_str()) {
            return;
        }
        self.selected = Some(path);
        self.card = None;
        self.loading = false;
        self.load_task = None;
        self.refresh(cx);
        cx.notify();
    }

    /// Show a file from the live list: open its folder and pick it.
    fn reveal(&mut self, path: String, cx: &mut Context<Self>) {
        self.folder = layout::folder_of(&path);
        if self.mode == Mode::Live {
            self.mode = Mode::Atlas;
        }
        self.select(path, cx);
    }

    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.card = None;
        cx.notify();
    }

    fn open_selected(&mut self, cx: &mut Context<Self>) {
        if let (Some(project), Some(path)) = (self.project.as_ref(), self.selected.as_ref()) {
            cx.emit(BrainViewEvent::OpenFile(project.join(path)));
        }
    }
}

fn read_brain(root: &Path, selected: Option<String>, want_links: bool) -> Result<Snapshot, String> {
    let project = project_brain::feed::brain_root(root).unwrap_or_else(|| root.to_path_buf());
    let brain = project_brain::shared(&project)?;
    let mut brain = brain.lock().map_err(|_| "The project brain is busy; try again.".to_string())?;
    let files = brain.map_files().map_err(|error| error.to_string())?;
    let live = brain.live(LIVE_ROWS).map_err(|error| error.to_string())?;
    let links = if want_links { Some(brain.map_links().map_err(|error| error.to_string())?) } else { None };
    let card = match selected {
        Some(path) => {
            let card = brain.file(&path).map_err(|error| error.to_string())?;
            Some((path, card))
        }
        None => None,
    };
    Ok(Snapshot { project, files, live, links, card })
}

fn now_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn age(millis: i64) -> String {
    let seconds = (millis / 1000).max(0);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{}m ago", seconds / 60),
        3600..86_400 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

fn clock(millis: i64) -> String {
    use chrono::TimeZone as _;
    chrono::Local.timestamp_millis_opt(millis).single().map_or_else(String::new, |time| time.format("%H:%M").to_string())
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "read" => "Read",
        "reread" => "Re-read",
        "edit" => "Edit",
        _ => "Note",
    }
}

fn thousands(value: u64) -> String {
    match value {
        0..1_000 => value.to_string(),
        1_000..1_000_000 => format!("{:.1}k", value as f64 / 1_000.).replace(".0k", "k"),
        _ => format!("{:.1}M", value as f64 / 1_000_000.).replace(".0M", "M"),
    }
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

impl BrainView {
    /// The map area's size from the last frame, or a guess before the first one.
    fn measured_area(&self) -> (f32, f32) {
        let measured = self.area.get();
        let (width, height) = (measured.width / px(1.), measured.height / px(1.));
        if width > 1. && height > 1. { (width, height) } else { (800., 500.) }
    }

    /// An invisible layer that records the map area's size and redraws when it changes.
    fn measure(&self) -> impl IntoElement + use<> {
        let area = self.area.clone();
        canvas(
            move |bounds, window, _| {
                if area.get() != bounds.size {
                    area.set(bounds.size);
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut modes = h_flex().flex_none().gap_0p5().items_center();
        for (id, label, target) in [("brain-mode-atlas", "Atlas", Mode::Atlas), ("brain-mode-live", "Live", Mode::Live), ("brain-mode-graph", "Graph", Mode::Graph)] {
            modes = modes.child(Button::new(id).ghost().small().label(label).selected(self.mode == target).on_click(cx.listener(move |this, _, _, cx| this.set_mode(target, cx))));
        }
        let place = if self.mode == Mode::Live { div().flex_1().into_any_element() } else { self.render_crumbs(cx).into_any_element() };
        let (mut lines, mut reads, mut rereads, mut edits) = (0u64, 0u32, 0u32, 0u32);
        for file in &self.files {
            lines += file.lines as u64;
            reads += file.reads;
            rereads += file.rereads;
            edits += file.edits;
        }
        let stats = format!("{} \u{b7} {} lines \u{b7} today {} reads, {} re-reads, {} edits", plural(self.files.len(), "file"), thousands(lines), reads, rereads, edits);
        h_flex()
            .flex_none()
            .h(theme::sizes::PANEL_HEADER_HEIGHT)
            .pl_3()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(ui::mirai_icon("brain").size(px(14.)).text_color(theme.primary))
            .child(modes)
            .child(div().flex_none().w(px(1.)).h(px(16.)).bg(theme.border))
            .child(place)
            .child(div().flex_none().truncate().text_xs().text_color(theme.muted_foreground).child(stats))
            .when(self.loading, |bar| bar.child(ui::spinner(theme.muted_foreground)))
            .when(self.mode != Mode::Live, |bar| {
                bar.child(
                    Button::new("brain-side-toggle")
                        .ghost()
                        .with_size(theme::sizes::PANEL_HEADER_HEIGHT)
                        .icon(ui::mirai_icon(if self.side_open { "layout-right-on" } else { "layout-right" }))
                        .tooltip(if self.side_open { "Hide the side panel" } else { "Show the side panel" })
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_side(cx))),
                )
            })
            .child(
                Button::new("brain-refresh")
                    .ghost()
                    .with_size(theme::sizes::PANEL_HEADER_HEIGHT)
                    .icon(ui::mirai_icon("refresh"))
                    .tooltip("Read the brain again")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
    }

    fn render_crumbs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut crumbs = h_flex().flex_1().min_w_0().gap_0p5().items_center().overflow_hidden();
        let project_name = self.project.as_ref().and_then(|project| project.file_name()).map_or("Project".to_string(), |name| name.to_string_lossy().into_owned());
        crumbs = crumbs.child(crumb("brain-crumb-top".into(), project_name, String::new(), self.folder.is_empty(), cx));
        let mut prefix = String::new();
        let parts: Vec<&str> = self.folder.trim_end_matches('/').split('/').filter(|part| !part.is_empty()).collect();
        for (index, part) in parts.iter().enumerate() {
            prefix.push_str(part);
            prefix.push('/');
            let last = index + 1 == parts.len();
            crumbs = crumbs.child(div().flex_none().text_xs().text_color(theme.muted_foreground).child("/")).child(crumb(("brain-crumb", index).into(), part.to_string(), prefix.clone(), last, cx));
        }
        crumbs
    }

    fn render_side(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let now = now_millis();
        let mut side = v_flex().id("brain-side").flex_1().min_h_0().overflow_y_scroll().pb_3();
        side = match self.selected.as_ref().and_then(|path| self.files.iter().find(|file| &file.path == path)) {
            Some(file) => side.child(self.render_selected(file, now, cx)),
            None => side.child(self.render_busiest(now, cx)),
        };
        side = side.child(section_title("Live", self.live.len().min(SIDE_LIVE_ROWS), cx));
        if self.live.is_empty() {
            side = side.child(div().px_3().py_1().text_xs().text_color(theme.muted_foreground).child("Agents' reads and edits show here as they happen."));
        }
        for (index, event) in self.live.iter().take(SIDE_LIVE_ROWS).enumerate() {
            let path = event.path.clone();
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            let kind = kind_label(&event.kind);
            let kind_color = match event.kind.as_str() {
                "edit" => theme.primary,
                "reread" => theme.warning,
                _ => theme.muted_foreground,
            };
            side = side.child(
                h_flex()
                    .id(("brain-live", index))
                    .h(px(24.))
                    .px_3()
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .text_xs()
                    .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                    .child(div().flex_none().w(px(36.)).font_family(theme::CODE_FONT).text_color(theme.muted_foreground).child(clock(event.time)))
                    .child(div().flex_none().w(px(52.)).text_color(kind_color).child(kind))
                    .child(div().flex_1().min_w_0().truncate().text_color(theme.foreground).child(name))
                    .child(div().flex_none().max_w(px(90.)).truncate().text_color(theme.muted_foreground).child(event.agent.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(path.clone(), cx))),
            );
        }
        v_flex().flex_none().w(RIGHT_WIDTH).h_full().border_l_1().border_color(theme.border).bg(theme.sidebar).child(side)
    }

    fn render_selected(&self, file: &MapFile, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let name = file.path.rsplit('/').next().unwrap_or(&file.path).to_string();
        let folder = layout::folder_of(&file.path);
        let meta = |label: &'static str, value: String| {
            h_flex().gap_2().text_xs().child(div().flex_none().w(px(70.)).text_color(theme.muted_foreground).child(label)).child(div().flex_1().min_w_0().truncate().text_color(theme.foreground).child(value))
        };
        let today = if file.reads + file.rereads + file.edits == 0 {
            "No agent actions".to_string()
        } else {
            format!("{} reads, {} re-reads, {} edits", file.reads, file.rereads, file.edits)
        };
        let last = if file.last_time > 0 { format!("{} by {}", age(now - file.last_time), if file.last_agent.is_empty() { "an agent" } else { &file.last_agent }) } else { "Not today".to_string() };
        let card = self.card.clone();
        v_flex()
            .p_3()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_none().size(px(9.)).rounded(ui::kit::tokens::radius_xs()).bg(palette::kind_color(&file.lang)))
                    .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(name))
                    .child(Button::new("brain-clear").ghost().small().icon(ui::mirai_icon("close")).tooltip("Back to the busiest files").on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx)))),
            )
            .when(!folder.is_empty(), |card| card.child(div().text_xs().truncate().text_color(theme.muted_foreground).child(folder)))
            .when(!file.purpose.is_empty(), |card| card.child(div().text_xs().text_color(theme.foreground).child(file.purpose.clone())))
            .child(meta("Size", format!("{} lines \u{b7} {}", thousands(file.lines as u64), palette::kind_label(&file.lang))))
            .child(meta("Today", today))
            .child(meta("Last", last))
            .child(h_flex().gap_2().child(Button::new("brain-open-file").outline().small().icon(ui::mirai_icon("file")).label("Open file").on_click(cx.listener(|this, _, _, cx| this.open_selected(cx)))))
            .child(match card {
                Some(text) => v_flex()
                    .mt_1()
                    .p_2()
                    .rounded(ui::kit::tokens::radius_md())
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .font_family(theme::CODE_FONT)
                    .text_color(theme.foreground)
                    .children(text.lines().map(|line| div().min_h(px(14.)).child(line.to_string())))
                    .into_any_element(),
                None => div().text_xs().text_color(theme.muted_foreground).child("Reading its card\u{2026}").into_any_element(),
            })
    }

    fn render_busiest(&self, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut busy: Vec<&MapFile> = self.files.iter().filter(|file| file.path.starts_with(&self.folder) && file.reads + file.rereads + file.edits > 0).collect();
        busy.sort_by(|a, b| (b.reads + b.rereads + b.edits * 2).cmp(&(a.reads + a.rereads + a.edits * 2)).then(b.last_time.cmp(&a.last_time)));
        busy.truncate(12);
        let mut list = v_flex().pb_2().border_b_1().border_color(theme.border).child(section_title("Busiest today", busy.len(), cx));
        if busy.is_empty() {
            list = list.child(div().px_3().py_1().text_xs().text_color(theme.muted_foreground).child("No agent has touched files here today. Pick a box to see what the brain knows about it."));
        }
        for (index, file) in busy.into_iter().enumerate() {
            let path = file.path.clone();
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            let counts = format!("{} reads{} \u{b7} {} edits", file.reads + file.rereads, if file.rereads > 0 { format!(" ({} again)", file.rereads) } else { String::new() }, file.edits);
            list = list.child(
                h_flex()
                    .id(("brain-busy", index))
                    .h(px(26.))
                    .px_3()
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .text_xs()
                    .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                    .child(div().flex_none().size(px(7.)).rounded(ui::kit::tokens::radius_xs()).bg(palette::kind_color(&file.lang)))
                    .child(div().flex_1().min_w_0().truncate().text_color(theme.foreground).child(name))
                    .child(div().flex_none().text_color(theme.muted_foreground).child(counts))
                    .child(div().flex_none().w(px(52.)).text_right().text_color(theme.muted_foreground).child(if file.last_time > 0 { age(now - file.last_time) } else { String::new() }))
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(path.clone(), cx))),
            );
        }
        list
    }
}

fn crumb(id: ElementId, label: String, prefix: String, current: bool, cx: &mut Context<BrainView>) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    div()
        .id(id)
        .flex_none()
        .max_w(px(180.))
        .truncate()
        .px_1()
        .rounded(ui::kit::tokens::radius_md())
        .text_xs()
        .when(current, |crumb| crumb.font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground))
        .when(!current, |crumb| crumb.text_color(theme.muted_foreground).cursor_pointer().hover(|style| style.bg(theme.foreground.opacity(0.06))))
        .child(label)
        .when(!current, |crumb| crumb.on_click(cx.listener(move |this, _, _, cx| this.open_folder(prefix.clone(), cx))))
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

impl Render for BrainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        self.drawn_at = Some(Instant::now());
        if !self.loaded && !self.loading {
            self.refresh(cx);
        }
        let root = h_flex().size_full().bg(theme.background);
        if self.root.is_none() {
            return root.child(v_flex().size_full().items_center().justify_center().child(ui::muted_row("Open a project folder to see its brain.", cx))).into_any_element();
        }
        if !self.loaded {
            return root
                .child(
                    v_flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(ui::spinner(theme.muted_foreground))
                        .child(div().text_xs().text_color(theme.muted_foreground).child("Mapping the project. The first time takes a few seconds.")),
                )
                .into_any_element();
        }
        if let (Some(error), true) = (self.error.clone(), self.files.is_empty()) {
            return root
                .child(
                    v_flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(ui::mirai_icon("brain").size_8().text_color(theme.muted_foreground))
                        .child(div().text_sm().child("The project brain could not be read"))
                        .child(div().max_w(px(420.)).text_xs().text_center().text_color(theme.muted_foreground).child(error)),
                )
                .into_any_element();
        }
        let header = self.render_header(cx).into_any_element();
        let middle = v_flex().flex_1().min_w_0().h_full().child(header);
        let middle = match self.mode {
            Mode::Atlas => middle.child(self.render_legend(cx)).child(self.render_map(cx)),
            Mode::Graph => middle.child(self.render_graph_legend(cx)).child(self.render_graph(cx)),
            Mode::Live => middle.child(self.render_live(cx)),
        };
        let root = root.child(middle);
        if self.mode == Mode::Live || !self.side_open {
            return root.into_any_element();
        }
        root.child(self.render_side(cx)).into_any_element()
    }
}
