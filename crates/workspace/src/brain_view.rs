//! The Brain tab: the project brain in three views. Atlas is a treemap where each box is a folder or file
//! sized by its lines and coloured by its kind (or by today's agent activity); Live is the full feed of
//! agent reads and edits; Graph shows how the boxes of a folder use each other. Folders open on click,
//! files show their brain card on the right. It reads the brain every few seconds while it is on screen
//! and stops when it is not.

mod atlas;
mod graph;
mod header;
mod layout;
mod live;
mod network;
mod palette;
mod side_panel;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use project_brain::map::{LiveEvent, MapFile, MapLink};

use crate::drawer::{loading_note, state_note};
use crate::settings_kit::CONTROL_HEIGHT;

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
            move |bounds, window, cx| {
                if area.get() != bounds.size {
                    area.set(bounds.size);
                    let view = window.current_view();
                    window.defer(cx, move |_, cx| cx.notify(view));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

}

impl Render for BrainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn_at = Some(Instant::now());
        if !self.loaded && !self.loading {
            self.refresh(cx);
        }
        let root = h_flex().size_full().bg(::theme::palette(cx).panel);
        if self.root.is_none() {
            return root.child(v_flex().size_full().child(state_note("brain", "Open a project folder to see its brain.", None, cx))).into_any_element();
        }
        if !self.loaded {
            return root.child(v_flex().size_full().child(loading_note("Mapping the project. The first time takes a few seconds.", cx))).into_any_element();
        }
        if let (Some(error), true) = (self.error.clone(), self.files.is_empty()) {
            let retry = Button::new("brain-retry").outline().h(CONTROL_HEIGHT).label("Retry").on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
            let line = format!("The project brain could not be read. {error}");
            return root.child(v_flex().size_full().child(state_note("brain", line, Some(retry.into_any_element()), cx))).into_any_element();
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
