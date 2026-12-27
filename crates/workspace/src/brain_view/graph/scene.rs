//! What one frame of the graph holds and how it is painted: links, pulses, nodes, ripples and names.

use super::*;

impl BrainView {
    /// Everything the canvas paints this frame, in screen units.
    pub(super) fn graph_scene(&self, now: i64, theme: &gpui_kit::component::Theme) -> Scene {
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
pub(super) struct Scene {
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
    pub(super) fn paint(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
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
                    run_font.weight = FontWeight::MEDIUM;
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
