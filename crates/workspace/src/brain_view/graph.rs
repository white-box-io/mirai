//! Graph: the project brain as a living network, like Obsidian's graph view. Each node is a folder or a
//! file, sized by how connected and how big it is; links are imports and package dependencies (grey),
//! files that change together in git (dashed) and what the brain learned from agents using files in the
//! same task (warm, glowing, thicker as it grows). Files agents touch light up and fire pulses along
//! their learned links. Drag the background to pan, scroll to zoom, drag a node to pull the net; click
//! a folder to open it, a file for its card, double-click a file to open it in the editor.

use std::hash::{Hash as _, Hasher as _};

use super::layout::{self, Child};
use super::network::{Link, Network, NodeSeed};
use super::palette;
use super::*;

/// Boxes drawn at most in the folder view.
const MAX_BOXES: usize = 90;
/// Files drawn at most in the all-files view.
const MAX_FILES: usize = 2500;
/// A file touched this recently glows and fires along its links.
const FIRING_MILLIS: i64 = 2 * 60 * 1000;
/// The ripple around a node lasts this long after an action.
const RIPPLE_MILLIS: i64 = 4000;
const MIN_ZOOM: f32 = 0.06;
const MAX_ZOOM: f32 = 6.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// The folders and files of the shown folder, each a node.
    Boxes,
    /// Every file under the shown folder.
    Files,
}

#[derive(Clone, Copy, PartialEq)]
struct Camera {
    x: f32,
    y: f32,
    zoom: f32,
}

enum Drag {
    Pan { from: Point<Pixels>, camera: Camera },
    Node { at: usize, from: Point<Pixels>, moved: bool },
}

pub(super) struct GraphState {
    net: Network,
    camera: Camera,
    /// The camera follows the net until the user moves it.
    follow: bool,
    drag: Option<Drag>,
    hovered: Option<usize>,
    pub(super) scope: Scope,
    /// Where the graph sits in the window, for turning the pointer into a spot on the graph.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    animating: bool,
    _animation: Option<Task<()>>,
}

impl Default for GraphState {
    fn default() -> Self {
        Self {
            net: Network::default(),
            camera: Camera { x: 0., y: 0., zoom: 1. },
            follow: true,
            drag: None,
            hovered: None,
            scope: Scope::Boxes,
            bounds: Rc::new(Cell::new(Bounds::default())),
            animating: false,
            _animation: None,
        }
    }
}

impl GraphState {
    pub(super) fn reset_view(&mut self) {
        self.hovered = None;
        self.drag = None;
        self.follow = true;
    }

    fn size(&self) -> (f32, f32) {
        let bounds = self.bounds.get();
        let (width, height) = (bounds.size.width / px(1.), bounds.size.height / px(1.));
        if width > 1. && height > 1. { (width, height) } else { (800., 500.) }
    }

    /// A pointer position in the window as a spot on the graph.
    fn to_world(&self, position: Point<Pixels>) -> (f32, f32) {
        let bounds = self.bounds.get();
        let (width, height) = self.size();
        let (local_x, local_y) = ((position.x - bounds.origin.x) / px(1.), (position.y - bounds.origin.y) / px(1.));
        (self.camera.x + (local_x - width / 2.) / self.camera.zoom, self.camera.y + (local_y - height / 2.) / self.camera.zoom)
    }

    /// Fits the whole net in view.
    fn fit(&mut self) {
        let Some((x0, y0, x1, y1)) = self.net.bounds() else { return };
        let (width, height) = self.size();
        let zoom = ((width - 60.) / (x1 - x0).max(1.)).min((height - 60.) / (y1 - y0).max(1.)).clamp(MIN_ZOOM, 2.2);
        self.camera = Camera { x: (x0 + x1) / 2., y: (y0 + y1) / 2., zoom };
    }

    /// Something agents did lately makes pulses run, so the picture keeps moving.
    fn firing(&self, now: i64) -> bool {
        self.net.nodes.iter().any(|node| node.seed.last_time > 0 && now - node.seed.last_time < FIRING_MILLIS)
    }
}

impl BrainView {
    fn set_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        if self.graph.scope != scope {
            self.graph.scope = scope;
            self.graph.reset_view();
            cx.notify();
        }
    }

    fn fit_graph(&mut self, cx: &mut Context<Self>) {
        self.graph.fit();
        self.graph.follow = true;
        cx.notify();
    }

    /// Runs the physics and the pulses frame by frame while the graph is shown and something moves.
    fn ensure_animation(&mut self, cx: &mut Context<Self>) {
        if self.graph.animating {
            return;
        }
        self.graph.animating = true;
        self.graph._animation = Some(cx.spawn(async move |this, cx| {
            loop {
                let fast = this.update(cx, |view, _| view.graph.net.moving() || view.graph.drag.is_some()).unwrap_or(false);
                cx.background_executor().timer(Duration::from_millis(if fast { 16 } else { 40 })).await;
                let keep = this.update(cx, |view, cx| view.animate(cx)).unwrap_or(false);
                if !keep {
                    break;
                }
            }
        }));
    }

    fn animate(&mut self, cx: &mut Context<Self>) -> bool {
        let shown = self.mode == Mode::Graph && self.drawn_at.is_some_and(|drawn| drawn.elapsed() < Duration::from_millis(600));
        let moving = self.graph.net.moving() || self.graph.drag.is_some();
        if !shown || !(moving || self.graph.firing(now_millis())) {
            self.graph.animating = false;
            return false;
        }
        if self.graph.net.moving() {
            self.graph.net.tick();
            if self.graph.follow {
                self.graph.fit();
            }
        }
        cx.notify();
        true
    }

    fn graph_mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let (x, y) = self.graph.to_world(event.position);
        let slack = 4. / self.graph.camera.zoom;
        match self.graph.net.hit(x, y, slack) {
            Some(at) if event.click_count >= 2 => {
                self.graph.drag = None;
                let seed = &self.graph.net.nodes[at].seed;
                if seed.folder {
                    self.open_folder(seed.key.clone(), cx);
                } else if let Some(project) = self.project.as_ref() {
                    cx.emit(BrainViewEvent::OpenFile(project.join(&seed.key)));
                }
            }
            Some(at) => self.graph.drag = Some(Drag::Node { at, from: event.position, moved: false }),
            None => self.graph.drag = Some(Drag::Pan { from: event.position, camera: self.graph.camera }),
        }
        cx.notify();
    }

    fn graph_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let held = event.pressed_button == Some(MouseButton::Left);
        match self.graph.drag.as_mut() {
            Some(Drag::Node { at, from, moved }) if held => {
                let travelled = ((event.position.x - from.x) / px(1.)).hypot((event.position.y - from.y) / px(1.));
                if travelled > 3. {
                    *moved = true;
                }
                if *moved {
                    let at = *at;
                    let (x, y) = self.graph.to_world(event.position);
                    self.graph.net.hold(at, x, y);
                    self.graph.net.heat(0.3);
                    self.graph.follow = false;
                    self.ensure_animation(cx);
                    cx.notify();
                }
            }
            Some(Drag::Pan { from, camera }) if held => {
                let zoom = camera.zoom;
                self.graph.camera = Camera { x: camera.x - ((event.position.x - from.x) / px(1.)) / zoom, y: camera.y - ((event.position.y - from.y) / px(1.)) / zoom, zoom };
                self.graph.follow = false;
                cx.notify();
            }
            _ => {
                if self.graph.drag.is_some() {
                    self.graph_mouse_up(cx);
                }
                let (x, y) = self.graph.to_world(event.position);
                let hovered = self.graph.net.hit(x, y, 4. / self.graph.camera.zoom);
                if hovered != self.graph.hovered {
                    self.graph.hovered = hovered;
                    cx.notify();
                }
            }
        }
    }

    fn graph_mouse_up(&mut self, cx: &mut Context<Self>) {
        match self.graph.drag.take() {
            Some(Drag::Node { at, moved, .. }) => {
                self.graph.net.release(at);
                if !moved && let Some(node) = self.graph.net.nodes.get(at) {
                    let (key, folder) = (node.seed.key.clone(), node.seed.folder);
                    if folder {
                        self.open_folder(key, cx);
                    } else {
                        self.select(key, cx);
                    }
                }
            }
            Some(Drag::Pan { .. }) | None => {}
        }
        cx.notify();
    }

    fn graph_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = match event.delta {
            ScrollDelta::Pixels(delta) => delta.y / px(1.),
            ScrollDelta::Lines(delta) => delta.y * 40.,
        };
        if delta == 0. {
            return;
        }
        let (x, y) = self.graph.to_world(event.position);
        let camera = self.graph.camera;
        let zoom = (camera.zoom * (delta * 0.0022).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
        // Keep the spot under the pointer where it is.
        self.graph.camera = Camera { x: x - (x - camera.x) * camera.zoom / zoom, y: y - (y - camera.y) * camera.zoom / zoom, zoom };
        self.graph.follow = false;
        cx.notify();
    }

    /// The nodes and links of the current scope, and a fingerprint of their shape.
    fn graph_data(&self) -> (Vec<NodeSeed>, Vec<Link>, u64) {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.folder.hash(&mut hasher);
        let (seeds, links) = match self.graph.scope {
            Scope::Boxes => {
                let mut boxes: Vec<Child> = layout::children(&self.files, &self.folder).into_iter().filter(|child| !child.rest).collect();
                boxes.truncate(MAX_BOXES);
                let edges = layout::edges(&boxes, &self.links, &self.folder);
                let seeds: Vec<NodeSeed> = boxes
                    .iter()
                    .map(|child| NodeSeed {
                        key: child.path.clone(),
                        name: child.name.clone(),
                        lang: child.lang.clone(),
                        folder: child.folder,
                        lines: child.lines,
                        files: child.files,
                        reads: child.reads,
                        rereads: child.rereads,
                        edits: child.edits,
                        last_time: child.last_time,
                        has_notes: self.files.iter().any(|file| file.has_notes && (file.path == child.path || (child.folder && file.path.starts_with(&child.path)))),
                    })
                    .collect();
                let links = edges.into_iter().map(|edge| Link { a: edge.a, b: edge.b, uses: edge.uses as f32, together: edge.together as f32, learned: edge.learned as f32 }).collect();
                (seeds, links)
            }
            Scope::Files => {
                let mut files: Vec<&MapFile> = self.files.iter().filter(|file| file.path.starts_with(&self.folder)).collect();
                if files.len() > MAX_FILES {
                    files.sort_by(|a, b| b.lines.cmp(&a.lines));
                    files.truncate(MAX_FILES);
                    files.sort_by(|a, b| a.path.cmp(&b.path));
                }
                let index: std::collections::HashMap<&str, usize> = files.iter().enumerate().map(|(at, file)| (file.path.as_str(), at)).collect();
                let mut sums: std::collections::HashMap<(usize, usize), (f32, f32, f32)> = std::collections::HashMap::new();
                for link in &self.links {
                    let (Some(&a), Some(&b)) = (index.get(link.src.as_str()), index.get(link.dst.as_str())) else { continue };
                    if a == b {
                        continue;
                    }
                    let entry = sums.entry((a.min(b), a.max(b))).or_insert((0., 0., 0.));
                    match link.kind.as_str() {
                        "changes_with" => entry.1 += link.weight as f32,
                        "used_with" => entry.2 += link.weight as f32,
                        _ => entry.0 += 1.,
                    }
                }
                let mut links: Vec<Link> = sums.into_iter().map(|((a, b), (uses, together, learned))| Link { a, b, uses, together, learned }).collect();
                links.sort_by(|x, y| (x.a, x.b).cmp(&(y.a, y.b)));
                let seeds = files
                    .iter()
                    .map(|file| NodeSeed {
                        key: file.path.clone(),
                        name: file.path.rsplit('/').next().unwrap_or(&file.path).to_string(),
                        lang: file.lang.clone(),
                        folder: false,
                        lines: file.lines as u64,
                        files: 1,
                        reads: file.reads,
                        rereads: file.rereads,
                        edits: file.edits,
                        last_time: file.last_time,
                        has_notes: file.has_notes,
                    })
                    .collect();
                (seeds, links)
            }
        };
        (self.graph.scope == Scope::Files).hash(&mut hasher);
        for seed in &seeds {
            seed.key.hash(&mut hasher);
        }
        for link in &links {
            (link.a, link.b, (link.weight() * 4.).round() as i64).hash(&mut hasher);
        }
        (seeds, links, hasher.finish())
    }

    pub(super) fn render_graph_legend(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let line = |color: Hsla, dashed: bool, thick: bool| {
            let mut segments = h_flex().flex_none().gap(px(if dashed { 3. } else { 0. })).items_center();
            for _ in 0..if dashed { 3 } else { 1 } {
                segments = segments.child(div().w(px(if dashed { 5. } else { 20. })).h(px(if thick { 3. } else { 1.5 })).rounded_full().bg(color));
            }
            segments
        };
        let learned = self.graph.net.links.iter().filter(|link| link.learned > 0.).count();
        let counts = format!("{} nodes \u{b7} {} links \u{b7} {} learned", self.graph.net.nodes.len(), self.graph.net.links.len(), learned);
        h_flex()
            .flex_none()
            .h(super::atlas::LEGEND_HEIGHT)
            .px_3()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_none()
                    .gap_0p5()
                    .items_center()
                    .child(Button::new("brain-scope-boxes").ghost().small().label("Folders").selected(self.graph.scope == Scope::Boxes).on_click(cx.listener(|this, _, _, cx| this.set_scope(Scope::Boxes, cx))))
                    .child(Button::new("brain-scope-files").ghost().small().label("All files").selected(self.graph.scope == Scope::Files).on_click(cx.listener(|this, _, _, cx| this.set_scope(Scope::Files, cx)))),
            )
            .child(h_flex().flex_none().gap_1().items_center().child(line(theme.foreground.opacity(0.4), false, false)).child("uses"))
            .child(h_flex().flex_none().gap_1().items_center().child(line(theme.primary.opacity(0.55), true, false)).child("change together"))
            .child(h_flex().flex_none().gap_1().items_center().child(line(theme.primary, false, true)).child("learned from agents"))
            .child(div().flex_1())
            .child(div().flex_none().child(counts))
            .child(Button::new("brain-graph-fit").ghost().small().icon(ui::mirai_icon("expand")).tooltip("Fit the whole graph in view").on_click(cx.listener(|this, _, _, cx| this.fit_graph(cx))))
    }

    pub(super) fn render_graph(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (seeds, links, signature) = self.graph_data();
        if self.graph.net.set(seeds, links, signature) {
            self.graph.hovered = None;
            self.graph.drag = None;
        }
        let now = now_millis();
        if self.graph.net.moving() || self.graph.firing(now) {
            self.ensure_animation(cx);
        }
        let empty = self.graph.net.nodes.is_empty();
        let bounds_cell = self.graph.bounds.clone();
        let scene = self.graph_scene(now, &theme);
        let painter = canvas(
            move |bounds, window, _| {
                if bounds_cell.get() != bounds {
                    bounds_cell.set(bounds);
                    window.refresh();
                }
            },
            move |bounds, _, window, cx| scene.paint(bounds, window, cx),
        )
        .absolute()
        .size_full();
        let card = self.graph.hovered.and_then(|at| self.hover_card(at, &theme));
        let note = if empty {
            Some(if self.loading { "Reading how the files link up\u{2026}" } else { "Nothing here yet." })
        } else if self.links.is_empty() && !self.loading {
            Some("No links yet. The brain finds imports, files that change together in git, and learns from agents' work.")
        } else {
            None
        };
        div()
            .id("brain-graph")
            .relative()
            .flex_1()
            .min_h_0()
            .m_2()
            .overflow_hidden()
            .rounded(ui::kit::tokens::radius_2xl())
            .border_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .when(self.graph.hovered.is_some(), |graph| graph.cursor_pointer())
            .child(painter)
            .children(card)
            .when_some(note, |graph, note| {
                graph.child(
                    div()
                        .absolute()
                        .top_2()
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(div().max_w(px(460.)).px_2().py_1().rounded(ui::kit::tokens::radius_md()).bg(theme.background).border_1().border_color(theme.border).text_xs().text_center().text_color(theme.muted_foreground).child(note)),
                )
            })
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| this.graph_mouse_down(event, cx)))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.graph_mouse_move(event, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.graph_mouse_up(cx)))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| this.graph_scroll(event, cx)))
            .into_any_element()
    }

    /// The little card beside the node under the pointer.
    fn hover_card(&self, at: usize, theme: &gpui_kit::component::Theme) -> Option<AnyElement> {
        let node = self.graph.net.nodes.get(at)?;
        let (width, height) = self.graph.size();
        let camera = self.graph.camera;
        let (sx, sy) = ((node.x - camera.x) * camera.zoom + width / 2., (node.y - camera.y) * camera.zoom + height / 2.);
        let left = (sx + node.radius * camera.zoom + 12.).min(width - 250.).max(6.);
        let top = (sy - 18.).clamp(6., (height - 140.).max(6.));
        let seed = &node.seed;
        let size = if seed.folder {
            format!("Folder \u{b7} {} \u{b7} {} lines \u{b7} mostly {}", plural(seed.files, "file"), thousands(seed.lines), palette::kind_label(&seed.lang))
        } else {
            format!("{} \u{b7} {} lines", palette::kind_label(&seed.lang), thousands(seed.lines))
        };
        let learned = self.graph.net.learned_around(at);
        let links = if learned > 0. { format!("{} links \u{b7} learned from {} tasks", node.degree, learned.round() as i64) } else { format!("{} links", node.degree) };
        let today = (seed.activity() > 0).then(|| format!("Today: {} reads, {} re-reads, {} edits", seed.reads, seed.rereads, seed.edits));
        let hint = if seed.folder { "Click to open" } else { "Click for its card \u{b7} double-click to open" };
        Some(
            v_flex()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(240.))
                .p_2()
                .gap_0p5()
                .rounded(ui::kit::tokens::radius_2xl())
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .shadow_md()
                .text_xs()
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(div().flex_none().size(px(8.)).rounded_full().bg(palette::kind_color(&seed.lang)))
                        .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(seed.name.clone())),
                )
                .child(div().truncate().text_color(theme.muted_foreground).child(seed.key.trim_end_matches('/').to_string()))
                .child(div().text_color(theme.foreground).child(size))
                .child(div().text_color(if learned > 0. { theme.primary } else { theme.foreground }).child(links))
                .when_some(today, |card, today| card.child(div().text_color(theme.foreground).child(today)))
                .when(seed.has_notes, |card| card.child(div().text_color(theme.foreground).child("Agents saved notes about it")))
                .child(div().mt_0p5().text_color(theme.muted_foreground).child(hint))
                .into_any_element(),
        )
    }

    /// Everything the canvas paints this frame, in screen units.
    fn graph_scene(&self, now: i64, theme: &gpui_kit::component::Theme) -> Scene {
        let net = &self.graph.net;
        let (width, height) = self.graph.size();
        let camera = self.graph.camera;
        let to_screen = |x: f32, y: f32| ((x - camera.x) * camera.zoom + width / 2., (y - camera.y) * camera.zoom + height / 2.);
        let hovered = self.graph.hovered;
        let lit: Vec<usize> = hovered.map(|at| net.neighbours(at)).unwrap_or_default();
        let is_lit = |at: usize| hovered == Some(at) || lit.contains(&at);
        let strongest = net.links.iter().map(Link::weight).fold(1f32, f32::max);
        let strongest_learned = net.links.iter().map(|link| link.learned).fold(1f32, f32::max);
        let busiest = net.nodes.iter().map(|node| node.seed.activity()).max().unwrap_or(0).max(1);
        let firing = |at: usize| net.nodes[at].seed.last_time > 0 && now - net.nodes[at].seed.last_time < FIRING_MILLIS;
        let zoom_text = ((camera.zoom - 0.45) / 0.5).clamp(0., 1.);

        let mut scene = Scene::default();
        for link in &net.links {
            let ((ax, ay), (bx, by)) = (to_screen(net.nodes[link.a].x, net.nodes[link.a].y), to_screen(net.nodes[link.b].x, net.nodes[link.b].y));
            let touches = hovered.is_some_and(|at| link.a == at || link.b == at);
            let dim = hovered.is_some() && !touches;
            let norm = (link.weight() / strongest).sqrt();
            if link.learned > 0. {
                let learned = (link.learned / strongest_learned).sqrt();
                let width = (1.2 + 3.2 * learned) * camera.zoom.sqrt().clamp(0.5, 1.6);
                let alpha = if dim { 0.06 } else { 0.35 + 0.5 * learned };
                scene.lines.push(SceneLine { from: (ax, ay), to: (bx, by), width: width * 3.2, color: theme.primary.opacity(alpha * 0.18), dashed: false });
                scene.lines.push(SceneLine { from: (ax, ay), to: (bx, by), width, color: theme.primary.opacity(alpha), dashed: false });
                if !dim && (firing(link.a) || firing(link.b)) {
                    let phase = ((now % 1400) as f32 / 1400. + (link.a % 7) as f32 / 7.) % 1.;
                    let (from, to) = if firing(link.a) { ((ax, ay), (bx, by)) } else { ((bx, by), (ax, ay)) };
                    scene.pulses.push(((from.0 + (to.0 - from.0) * phase, from.1 + (to.1 - from.1) * phase), 2.5 + width * 0.6));
                }
            } else if link.uses > 0. {
                let alpha = if dim { 0.04 } else if touches { 0.7 } else { 0.10 + 0.28 * norm };
                scene.lines.push(SceneLine { from: (ax, ay), to: (bx, by), width: (0.7 + 1.6 * norm) * camera.zoom.sqrt().clamp(0.5, 1.4), color: theme.foreground.opacity(alpha), dashed: false });
            } else {
                let alpha = if dim { 0.04 } else if touches { 0.8 } else { 0.18 + 0.3 * norm };
                scene.lines.push(SceneLine { from: (ax, ay), to: (bx, by), width: 1., color: theme.primary.opacity(alpha), dashed: true });
            }
        }
        let mut order: Vec<usize> = (0..net.nodes.len()).collect();
        order.sort_by(|a, b| net.nodes[*a].radius.total_cmp(&net.nodes[*b].radius));
        for &at in &order {
            let node = &net.nodes[at];
            let (x, y) = to_screen(node.x, node.y);
            let radius = (node.radius * camera.zoom).max(1.6);
            if x < -radius * 3. || y < -radius * 3. || x > width + radius * 3. || y > height + radius * 3. {
                continue;
            }
            let dim = hovered.is_some() && !is_lit(at);
            let activity = node.seed.activity();
            let base = match self.color_by {
                ColorBy::Kind => palette::kind_color(&node.seed.lang),
                ColorBy::Activity if activity > 0 => theme.primary,
                ColorBy::Activity => theme.muted_foreground,
            };
            let heat = (activity as f32 / busiest as f32).sqrt();
            if !dim && (activity > 0 || node.seed.has_notes) {
                let glow = if activity > 0 { theme.primary.opacity(0.10 + 0.22 * heat) } else { base.opacity(0.16) };
                scene.discs.push(((x, y), radius * (1.9 + heat * 0.8), glow));
            }
            let age = now - node.seed.last_time;
            if node.seed.last_time > 0 && age < RIPPLE_MILLIS {
                let progress = age as f32 / RIPPLE_MILLIS as f32;
                scene.rings.push(((x, y), radius + 4. + progress * 26., theme.primary.opacity(0.7 * (1. - progress))));
            }
            let selected = !node.seed.folder && self.selected.as_deref() == Some(node.seed.key.as_str());
            if selected || hovered == Some(at) {
                scene.discs.push(((x, y), radius + 2.5, theme.foreground.opacity(0.9)));
            }
            let core = if dim { base.opacity(0.18) } else if self.color_by == ColorBy::Activity && activity > 0 { theme.primary.opacity(0.45 + 0.55 * heat) } else { base.opacity(0.95) };
            scene.discs.push(((x, y), radius, core));
            if radius > 4. && !dim {
                scene.discs.push(((x - radius * 0.25, y - radius * 0.25), radius * 0.38, gpui_kit::white().opacity(0.22)));
            }
        }
        // Names, biggest nodes first, so the labels that matter win the space.
        let mut labelled = 0;
        for &at in order.iter().rev() {
            let node = &net.nodes[at];
            let (x, y) = to_screen(node.x, node.y);
            let radius = (node.radius * camera.zoom).max(1.6);
            if x < 0. || y < 0. || x > width || y > height {
                continue;
            }
            let selected = !node.seed.folder && self.selected.as_deref() == Some(node.seed.key.as_str());
            let dim = hovered.is_some() && !is_lit(at);
            let show = is_lit(at) || selected || (self.graph.scope == Scope::Boxes && labelled < 40) || (radius >= 5. && zoom_text > 0.);
            if !show || labelled >= 220 {
                continue;
            }
            labelled += 1;
            let alpha = if is_lit(at) || selected { 1. } else if dim { 0.25 } else if self.graph.scope == Scope::Boxes { 0.9 } else { zoom_text * 0.9 };
            if alpha > 0.05 {
                scene.labels.push(SceneLabel { text: node.seed.name.clone(), at: (x, y + radius + 3.), color: theme.foreground.opacity(alpha), bold: node.seed.folder || is_lit(at) });
            }
        }
        scene
    }
}

/// What one frame of the graph paints.
#[derive(Default)]
struct Scene {
    lines: Vec<SceneLine>,
    pulses: Vec<((f32, f32), f32)>,
    discs: Vec<((f32, f32), f32, Hsla)>,
    rings: Vec<((f32, f32), f32, Hsla)>,
    labels: Vec<SceneLabel>,
}

struct SceneLine {
    from: (f32, f32),
    to: (f32, f32),
    width: f32,
    color: Hsla,
    dashed: bool,
}

struct SceneLabel {
    text: String,
    at: (f32, f32),
    color: Hsla,
    bold: bool,
}

impl Scene {
    fn paint(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let origin = bounds.origin;
        let spot = |(x, y): (f32, f32)| point(origin.x + px(x), origin.y + px(y));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for line in &self.lines {
                let mut builder = PathBuilder::stroke(px(line.width.max(0.5)));
                if line.dashed {
                    builder = builder.dash_array(&[px(5.), px(4.)]);
                }
                builder.add_polygon(&[spot(line.from), spot(line.to)], false);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, line.color);
                }
            }
            for (center, radius) in &self.pulses {
                disc(window, spot(*center), *radius * 2.2, cx.theme().primary.opacity(0.22));
                disc(window, spot(*center), *radius, cx.theme().primary);
            }
            for (center, radius, color) in &self.discs {
                disc(window, spot(*center), *radius, *color);
            }
            for (center, radius, color) in &self.rings {
                let points: Vec<Point<Pixels>> = (0..48)
                    .map(|step| {
                        let angle = step as f32 / 48. * std::f32::consts::TAU;
                        spot((center.0 + radius * angle.cos(), center.1 + radius * angle.sin()))
                    })
                    .collect();
                let mut builder = PathBuilder::stroke(px(1.5));
                builder.add_polygon(&points, true);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, *color);
                }
            }
            let font = window.text_style().font();
            for label in &self.labels {
                let mut run_font = font.clone();
                if label.bold {
                    run_font.weight = FontWeight::SEMIBOLD;
                }
                let run = TextRun { len: label.text.len(), font: run_font, color: label.color, background_color: None, underline: None, strikethrough: None };
                let shaped = window.text_system().shape_line(SharedString::from(label.text.clone()), px(11.), &[run], None);
                let left = label.at.0 - (shaped.width / px(1.)) / 2.;
                let _ = shaped.paint(spot((left, label.at.1)), px(14.), TextAlign::Left, None, window, cx);
            }
        });
    }
}

fn disc(window: &mut Window, center: Point<Pixels>, radius: f32, color: Hsla) {
    window.paint_quad(fill(Bounds::centered_at(center, size(px(radius * 2.), px(radius * 2.))), color).corner_radii(px(radius)));
}
