//! The hero illustration: every Mirai agent on a ring around Mirai's tile. Agents that are connected get a
//! blue link and a halo; the rest keep a dashed link until they are set up.
//!
//! Motion follows Synara's `scene-*` animations: the core and tiles rise in, the links draw out of the
//! core, and a packet plus a halo repeat three times on connected agents, then everything rests.
//! Nothing runs once the last cycle ends. The slow tile drift and the turn of the outer guide are left out.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::f32::consts::PI;
use std::time::Instant;

use super::artwork::Artwork;
use super::detect::FAMILIES;
use super::tokens::live_color;

const CANVAS: f32 = 560.;
const CENTER: f32 = CANVAS / 2.;
const RING_RADIUS: f32 = 190.;
const TILE_SIZE: f32 = 72.;
const CORE_SIZE: f32 = 168.;
const GLYPH_SIZE: f32 = 36.;
const INNER_GUIDE_RADIUS: f32 = 118.;
const OUTER_GUIDE_RADIUS: f32 = 250.;
const PACKET_START_RADIUS: f32 = CORE_SIZE / 2. + 4.;
const PACKET_END_RADIUS: f32 = RING_RADIUS - TILE_SIZE / 2. - 6.;
const TILE_DELAY_MS: f32 = 220.;
const TILE_STAGGER_MS: f32 = 70.;
const RISE_MS: f32 = 560.;
const FADE_IN_MS: f32 = 700.;
const DRAW_MS: f32 = 800.;
const CYCLES: f32 = 3.;
const PACKET_MS: f32 = 2400.;
const HALO_MS: f32 = 2800.;

/// The ring's design canvas plus the margin Synara's `FitStage` gives it.
const DESIGN_WIDTH: f32 = CANVAS + 80.;
const DESIGN_HEIGHT: f32 = CANVAS + 40.;

#[derive(Clone, Copy)]
struct Node {
    index: usize,
    cos: f32,
    sin: f32,
    live: bool,
}

impl Node {
    fn tile_delay_ms(&self) -> f32 {
        TILE_DELAY_MS + self.index as f32 * TILE_STAGGER_MS
    }

    fn link_delay_ms(&self) -> f32 {
        links_delay_ms() + self.index as f32 * 40.
    }

    fn packet_delay_ms(&self) -> f32 {
        links_delay_ms() + 600. + self.index as f32 * 380.
    }

    fn halo_delay_ms(&self) -> f32 {
        self.index as f32 * 350.
    }
}

fn links_delay_ms() -> f32 {
    TILE_DELAY_MS + FAMILIES.len() as f32 * TILE_STAGGER_MS
}

fn nodes(is_live: &dyn Fn(&str) -> bool) -> Vec<Node> {
    let count = FAMILIES.len();
    FAMILIES
        .iter()
        .enumerate()
        .map(|(index, family)| {
            let angle = (-90. + index as f32 * 360. / count as f32) * PI / 180.;
            Node { index, cos: angle.cos(), sin: angle.sin(), live: is_live(family.key) }
        })
        .collect()
}

/// 0 before `delay`, 1 after `delay + duration`.
fn phase(elapsed_ms: f32, delay_ms: f32, duration_ms: f32) -> f32 {
    ((elapsed_ms - delay_ms) / duration_ms).clamp(0., 1.)
}

/// When the last motion ends, in milliseconds after the ring appeared.
fn animation_end_ms(nodes: &[Node]) -> f32 {
    let mut end = links_delay_ms() + 40. * nodes.len() as f32 + DRAW_MS;
    for node in nodes.iter().filter(|node| node.live) {
        end = end.max(node.packet_delay_ms() + CYCLES * PACKET_MS).max(node.halo_delay_ms() + CYCLES * HALO_MS);
    }
    end
}

pub(super) struct Ring<'a> {
    pub artwork: &'a Artwork,
    pub dark: bool,
    pub started: Instant,
    /// Room the stage leaves for the ring.
    pub stage: (f32, f32),
}

pub(super) fn render_ring(ring: Ring, is_live: &dyn Fn(&str) -> bool, window: &Window, cx: &App) -> AnyElement {
    let nodes = nodes(is_live);
    let elapsed_ms = ring.started.elapsed().as_secs_f32() * 1000.;
    if elapsed_ms < animation_end_ms(&nodes) {
        window.request_animation_frame();
    }
    let scale = (ring.stage.0 / DESIGN_WIDTH).min(ring.stage.1 / DESIGN_HEIGHT).clamp(0.2, 1.);
    let canvas_size = CANVAS * scale;
    let left = (ring.stage.0 - canvas_size) / 2.;
    let top = (ring.stage.1 - canvas_size) / 2.;

    let theme = cx.theme();
    let painted_nodes = nodes.clone();
    let (foreground, live) = (theme.foreground, live_color(cx));
    let strokes = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint_scene(bounds, scale, elapsed_ms, &painted_nodes, foreground, live, window),
    )
    .absolute()
    .size_full();

    let tiles = nodes.iter().map(|node| tile(node, &ring, scale, elapsed_ms, cx));
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .size(px(canvas_size))
        .child(strokes)
        .children(tiles)
        .child(core(scale, elapsed_ms, cx))
        .into_any_element()
}

fn tile(node: &Node, ring: &Ring, scale: f32, elapsed_ms: f32, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let rise = ease_out_quint()(phase(elapsed_ms, node.tile_delay_ms(), RISE_MS));
    let size = TILE_SIZE * scale * (0.94 + 0.06 * rise);
    let center_x = (CENTER + RING_RADIUS * node.cos) * scale;
    let center_y = (CENTER + RING_RADIUS * node.sin) * scale + 10. * scale * (1. - rise);
    let key = FAMILIES[node.index].key;
    let shadow = vec![
        BoxShadow { color: black().opacity(0.06), offset: point(px(0.), px(scale)), blur_radius: px(2. * scale), spread_radius: px(0.), inset: false },
        BoxShadow { color: black().opacity(0.35), offset: point(px(0.), px(16. * scale)), blur_radius: px(32. * scale), spread_radius: px(-14. * scale), inset: false },
    ];
    div()
        .absolute()
        .left(px(center_x - size / 2.))
        .top(px(center_y - size / 2.))
        .size(px(size))
        .rounded(px(6. * scale))
        .bg(::theme::palette(cx).raised)
        .shadow(shadow)
        .when(ring.dark, |tile| tile.border_1().border_color(theme.foreground.opacity(0.1)))
        .opacity(rise)
        .flex()
        .items_center()
        .justify_center()
        .child(img(ring.artwork.glyph(key, ring.dark)).size(px(GLYPH_SIZE * scale)))
        .into_any_element()
}

fn core(scale: f32, elapsed_ms: f32, cx: &App) -> AnyElement {
    let rise = ease_out_quint()(phase(elapsed_ms, 0., RISE_MS));
    let size = CORE_SIZE * scale * (0.94 + 0.06 * rise);
    let center = CENTER * scale + 10. * scale * (1. - rise);
    div()
        .absolute()
        .left(px(CENTER * scale - size / 2.))
        .top(px(center - size / 2.))
        .size(px(size))
        .opacity(rise)
        .flex()
        .items_center()
        .justify_center()
        .bg(::theme::palette(cx).raised)
        .border_1()
        .border_color(::theme::palette(cx).line_strong)
        .child(crate::mirai_mark::mirai_mark(px(size * 0.5), cx))
        .into_any_element()
}

fn paint_scene(bounds: Bounds<Pixels>, scale: f32, elapsed_ms: f32, nodes: &[Node], foreground: Hsla, live: Hsla, window: &mut Window) {
    let center = point(bounds.origin.x + px(CENTER * scale), bounds.origin.y + px(CENTER * scale));
    let at = |radius: f32, node: &Node| point(center.x + px(radius * scale * node.cos), center.y + px(radius * scale * node.sin));
    let guides_fade = ease_out_quint()(phase(elapsed_ms, 0., FADE_IN_MS));

    for radius in [INNER_GUIDE_RADIUS, RING_RADIUS] {
        paint_stroke(window, &circle_points(center, radius * scale), true, 1., None, foreground.opacity(0.12 * guides_fade));
    }
    paint_stroke(window, &circle_points(center, OUTER_GUIDE_RADIUS * scale), true, 1., Some((2., 7.)), foreground.opacity(0.16 * guides_fade));

    for node in nodes {
        let end = at(RING_RADIUS, node);
        if node.live {
            let drawn = ease_out_quint()(phase(elapsed_ms, node.link_delay_ms(), DRAW_MS));
            let tip = point(center.x + (end.x - center.x) * drawn, center.y + (end.y - center.y) * drawn);
            if drawn > 0. {
                paint_stroke(window, &[center, tip], false, 1.5, None, live);
            }
        } else {
            let fade = phase(elapsed_ms, node.link_delay_ms(), FADE_IN_MS);
            paint_stroke(window, &[center, end], false, 1., Some((2., 5.)), foreground.opacity(0.32 * fade));
        }
    }

    for node in nodes.iter().filter(|node| node.live) {
        paint_halo(window, center, scale, elapsed_ms, node, live);
        paint_packet(window, center, scale, elapsed_ms, node, live);
    }
}

fn circle_points(center: Point<Pixels>, radius: f32) -> Vec<Point<Pixels>> {
    const SEGMENTS: usize = 180;
    (0..SEGMENTS)
        .map(|segment| {
            let angle = segment as f32 / SEGMENTS as f32 * 2. * PI;
            point(center.x + px(radius * angle.cos()), center.y + px(radius * angle.sin()))
        })
        .collect()
}

fn paint_stroke(window: &mut Window, points: &[Point<Pixels>], closed: bool, width: f32, dashes: Option<(f32, f32)>, color: Hsla) {
    let mut builder = PathBuilder::stroke(px(width));
    if let Some((on, off)) = dashes {
        builder = builder.dash_array(&[px(on), px(off)]);
    }
    builder.add_polygon(points, closed);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_disc(window: &mut Window, center: Point<Pixels>, radius: f32, color: Hsla) {
    window.paint_quad(fill(Bounds::centered_at(center, size(px(radius * 2.), px(radius * 2.))), color).corner_radii(px(radius)));
}

/// A dot leaving the core, running out along the link and fading at the tile.
fn paint_packet(window: &mut Window, center: Point<Pixels>, scale: f32, elapsed_ms: f32, node: &Node, color: Hsla) {
    let cycle = (elapsed_ms - node.packet_delay_ms()) / PACKET_MS;
    if !(0. ..CYCLES).contains(&cycle) {
        return;
    }
    let t = cycle.fract();
    let travel = ease_in_out((t / 0.7).min(1.));
    let opacity = if t < 0.15 {
        t / 0.15
    } else if t < 0.7 {
        1.
    } else {
        (1. - (t - 0.7) / 0.12).max(0.)
    };
    let radius = PACKET_START_RADIUS + (PACKET_END_RADIUS - PACKET_START_RADIUS) * travel;
    let position = point(center.x + px(radius * scale * node.cos), center.y + px(radius * scale * node.sin));
    paint_disc(window, position, 3.5 * scale, color.opacity(opacity));
}

/// A soft ring that swells and fades around a connected tile.
fn paint_halo(window: &mut Window, center: Point<Pixels>, scale: f32, elapsed_ms: f32, node: &Node, color: Hsla) {
    let cycle = (elapsed_ms - node.halo_delay_ms()) / HALO_MS;
    if !(0. ..CYCLES).contains(&cycle) || elapsed_ms < node.tile_delay_ms() {
        return;
    }
    let t = ease_out_quint()(cycle.fract());
    let radius = (TILE_SIZE / 2. + 16.) * scale * (0.94 + (1.32 - 0.94) * t);
    let tile_center = point(center.x + px(RING_RADIUS * scale * node.cos), center.y + px(RING_RADIUS * scale * node.sin));
    let bounds = Bounds::centered_at(tile_center, size(px(radius * 2.), px(radius * 2.)));
    let alpha = 0.5 * 0.6 * (1. - t);
    window.paint_quad(fill(bounds, gpui_kit::transparent_black()).corner_radii(px(radius)).border_widths(px(1.)).border_color(color.opacity(alpha)));
}
