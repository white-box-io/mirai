//! Graph: how the boxes of the shown folder use each other. Each circle is a folder or file of that
//! folder, sized by its lines and coloured by its kind, with a warm ring when agents touched it today.
//! A solid line means files on one side import files on the other (or one package depends on the
//! other); a dashed line means they keep changing in the same commits. Pointing at a circle lights up its lines; a folder opens on click.
//! The layout is worked out once per folder and size, so the picture holds still between reads.

use std::collections::HashSet;
use std::hash::{Hash as _, Hasher as _};

use super::layout::{self, Child, Edge, Rect};
use super::palette;
use super::*;

/// Circles drawn at most; the biggest boxes of the folder are kept.
const MAX_NODES: usize = 60;
/// Labels shown when nothing is pointed at: the biggest circles only, so names don't pile up.
const LABELLED: usize = 24;
const ITERATIONS: usize = 300;

pub(super) struct GraphCache {
    key: (String, i32, i32, u64),
    paths: Vec<String>,
    edges: Vec<Edge>,
    spots: Vec<(f32, f32)>,
    radii: Vec<f32>,
}

impl BrainView {
    fn set_hovered(&mut self, path: String, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            if self.hovered.as_deref() != Some(path.as_str()) {
                self.hovered = Some(path);
                cx.notify();
            }
        } else if self.hovered.as_deref() == Some(path.as_str()) {
            self.hovered = None;
            cx.notify();
        }
    }

    pub(super) fn render_graph_legend(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let total = layout::children(&self.files, &self.folder).iter().filter(|child| !child.rest).count();
        let line = |dashed: bool| {
            let mut segments = h_flex().flex_none().gap(px(if dashed { 3. } else { 0. })).items_center();
            for _ in 0..if dashed { 3 } else { 1 } {
                segments = segments.child(div().w(px(if dashed { 5. } else { 22. })).h(px(2.)).bg(if dashed { theme.primary.opacity(0.7) } else { theme.foreground.opacity(0.45) }));
            }
            segments
        };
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
            .child(h_flex().flex_none().gap_1().items_center().child(line(false)).child("uses (imports, package dependencies)"))
            .child(h_flex().flex_none().gap_1().items_center().child(line(true)).child("change together"))
            .child(h_flex().flex_none().gap_1().items_center().child(div().size(px(10.)).rounded_full().border_2().border_color(theme.primary)).child("agent actions today"))
            .child(div().flex_none().child("size = lines, colour = kind"))
            .child(div().flex_1())
            .when(total > MAX_NODES, |row| row.child(div().flex_none().child(format!("Showing the {MAX_NODES} biggest of {total}"))))
            .child(div().flex_none().child("Click a folder to open it"))
    }

    pub(super) fn render_graph(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let body = div().relative().flex_1().min_h_0().m_2().overflow_hidden().child(self.measure());
        if self.links.is_empty() {
            let text = if self.loading { "Reading how the files link up\u{2026}" } else { "No links between files yet. The brain finds imports in code files and files that change together in git." };
            return body.child(v_flex().size_full().items_center().justify_center().child(div().max_w(px(420.)).text_xs().text_center().text_color(theme.muted_foreground).child(text))).into_any_element();
        }
        let mut nodes: Vec<Child> = layout::children(&self.files, &self.folder).into_iter().filter(|child| !child.rest).collect();
        nodes.truncate(MAX_NODES);
        if nodes.is_empty() {
            return body.child(v_flex().size_full().items_center().justify_center().child(div().text_xs().text_color(theme.muted_foreground).child("Nothing here yet."))).into_any_element();
        }
        let (width, height) = self.measured_area();
        let key = graph_key(&self.folder, width, height, &nodes, self.links.len());
        if self.graph.as_ref().is_none_or(|cache| cache.key != key) {
            let edges = layout::edges(&nodes, &self.links, &self.folder);
            let biggest = nodes.iter().map(|node| node.lines).max().unwrap_or(1).max(1) as f32;
            let scale = (width.min(height) / 520.).clamp(0.6, 1.4);
            let radii: Vec<f32> = nodes.iter().map(|node| (7. + 23. * (node.lines as f32 / biggest).sqrt()) * scale).collect();
            let spots = layout::force_layout(&radii, &edges, Rect { x: 0., y: 0., w: width, h: height - 16. }, ITERATIONS);
            self.graph = Some(GraphCache { key, paths: nodes.iter().map(|node| node.path.clone()).collect(), edges, spots, radii });
        }
        let Some(cache) = self.graph.as_ref() else { return body.into_any_element() };
        let now = now_millis();
        let hovered = self.hovered.as_ref().and_then(|path| cache.paths.iter().position(|candidate| candidate == path));
        let neighbours: HashSet<usize> = match hovered {
            Some(at) => cache.edges.iter().filter_map(|edge| if edge.a == at { Some(edge.b) } else if edge.b == at { Some(edge.a) } else { None }).chain([at]).collect(),
            None => HashSet::new(),
        };
        let strongest = cache.edges.iter().map(Edge::strength).fold(1f32, f32::max);
        let lines: Vec<((f32, f32), (f32, f32), f32, bool, Hsla)> = cache
            .edges
            .iter()
            .map(|edge| {
                let norm = edge.strength() / strongest;
                let lit = hovered.is_some_and(|at| edge.a == at || edge.b == at);
                let dashed = edge.uses == 0;
                let color = match (hovered.is_some(), lit, dashed) {
                    (true, true, _) => theme.primary.opacity(0.9),
                    (true, false, _) => theme.foreground.opacity(0.05),
                    (false, _, true) => theme.primary.opacity(0.18 + 0.3 * norm),
                    (false, _, false) => theme.foreground.opacity(0.12 + 0.38 * norm),
                };
                (cache.spots[edge.a], cache.spots[edge.b], 1. + 2.5 * norm, dashed, color)
            })
            .collect();
        let area = self.area.clone();
        let edges_layer = canvas(
            move |bounds, window, _| {
                if area.get() != bounds.size {
                    area.set(bounds.size);
                    window.refresh();
                }
            },
            move |bounds, _, window, _| {
                let origin = bounds.origin;
                for (from, to, width, dashed, color) in &lines {
                    let mut builder = PathBuilder::stroke(px(*width));
                    if *dashed {
                        builder = builder.dash_array(&[px(5.), px(4.)]);
                    }
                    builder.add_polygon(&[point(origin.x + px(from.0), origin.y + px(from.1)), point(origin.x + px(to.0), origin.y + px(to.1))], false);
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, *color);
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let mut labelled: Vec<usize> = (0..nodes.len()).collect();
        labelled.sort_by(|a, b| cache.radii[*b].total_cmp(&cache.radii[*a]));
        labelled.truncate(LABELLED);
        let mut circles: Vec<AnyElement> = Vec::new();
        let mut labels: Vec<AnyElement> = Vec::new();
        for (at, node) in nodes.iter().enumerate() {
            let (x, y) = cache.spots[at];
            let radius = cache.radii[at];
            let activity = node.activity();
            let fresh = node.last_time > 0 && now - node.last_time < JUST_NOW_MILLIS;
            let selected = !node.folder && self.selected.as_deref() == Some(node.path.as_str());
            let dimmed = hovered.is_some() && !neighbours.contains(&at);
            let color = palette::kind_color(&node.lang);
            let ring = if selected {
                theme.foreground
            } else if activity > 0 {
                theme.primary.opacity(if fresh { 1. } else { 0.75 })
            } else {
                theme.background
            };
            let degree = cache.edges.iter().filter(|edge| edge.a == at || edge.b == at).count();
            let tip = node_tip(node, degree);
            let (path, folder) = (node.path.clone(), node.folder);
            let hover_path = node.path.clone();
            circles.push(
                div()
                    .id(SharedString::from(format!("brain-node:{}", node.path)))
                    .absolute()
                    .left(px(x - radius))
                    .top(px(y - radius))
                    .size(px(radius * 2.))
                    .rounded_full()
                    .bg(color.opacity(if dimmed { 0.25 } else if node.folder { 0.75 } else { 0.9 }))
                    .border(px(if activity > 0 || selected { 2.5 } else { 1.5 }))
                    .border_color(ring)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(folder && radius >= 13., |circle| circle.child(ui::mirai_icon("folder").size(px(12.)).text_color(theme.background)))
                    .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| this.set_hovered(hover_path.clone(), *hovered, cx)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if folder {
                            this.open_folder(path.clone(), cx);
                        } else {
                            this.select(path.clone(), cx);
                        }
                    }))
                    .into_any_element(),
            );
            let show_label = if hovered.is_some() { neighbours.contains(&at) } else { labelled.contains(&at) };
            if show_label {
                labels.push(
                    div()
                        .absolute()
                        .left(px(x - 70.))
                        .top(px(y + radius + 2.))
                        .w(px(140.))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .max_w_full()
                                .truncate()
                                .px_1()
                                .rounded(px(3.))
                                .bg(theme.background.opacity(0.8))
                                .text_xs()
                                .when(node.folder, |label| label.font_weight(FontWeight::SEMIBOLD))
                                .text_color(if dimmed { theme.muted_foreground } else { theme.foreground })
                                .child(node.name.clone()),
                        )
                        .into_any_element(),
                );
            }
        }
        let note = cache.edges.is_empty().then(|| {
            div()
                .absolute()
                .top_2()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(div().px_2().py_1().rounded(px(4.)).bg(theme.sidebar).border_1().border_color(theme.border).text_xs().text_color(theme.muted_foreground).child("No links between these boxes. Open a folder to see the links inside it."))
        });
        body.child(edges_layer).children(labels).children(circles).children(note).into_any_element()
    }
}

/// Same folder, size and boxes keep the same picture.
fn graph_key(folder: &str, width: f32, height: f32, nodes: &[Child], link_count: usize) -> (String, i32, i32, u64) {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for node in nodes {
        node.path.hash(&mut hasher);
        node.lines.hash(&mut hasher);
    }
    link_count.hash(&mut hasher);
    (folder.to_string(), (width / 8.).round() as i32, (height / 8.).round() as i32, hasher.finish())
}

fn node_tip(node: &Child, degree: usize) -> String {
    let mut lines = vec![node.path.trim_end_matches('/').to_string()];
    if node.folder {
        lines.push(format!("Folder \u{b7} {} \u{b7} {} lines \u{b7} mostly {}", plural(node.files, "file"), thousands(node.lines), palette::kind_label(&node.lang)));
    } else {
        lines.push(format!("{} \u{b7} {} lines", palette::kind_label(&node.lang), thousands(node.lines)));
    }
    lines.push(match degree {
        0 => "No links to the others here".into(),
        1 => "Linked to 1 other here".into(),
        count => format!("Linked to {count} others here"),
    });
    if node.activity() > 0 {
        lines.push(format!("Today: {} reads, {} re-reads, {} edits", node.reads, node.rereads, node.edits));
    }
    lines.push(if node.folder { "Click to open".into() } else { "Click for its brain card".into() });
    lines.join("\n")
}
