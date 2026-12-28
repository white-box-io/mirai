//! What the commit graph draws: lane lines and dots, author avatars and ref chips.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::data::{self, RefKind, RefLabel};
use super::lanes::{GraphRow, Segment};

const LANE_WIDTH: f32 = 14.;
const GRAPH_PADDING: f32 = 6.;
/// Lanes past this are cut off so a busy repository leaves room for the text.
const MAX_LANES: usize = 12;
const DOT_RADIUS: f32 = 4.;
const LINE_WIDTH: f32 = 1.6;

pub(super) fn lane_color(index: usize) -> Hsla {
    const HUES: [f32; 8] = [0.58, 0.38, 0.08, 0.78, 0.0, 0.5, 0.14, 0.9];
    hsla(HUES[index % HUES.len()], 0.62, 0.56, 1.)
}

/// A steady colour per author, from their email.
fn person_color(email: &str) -> Hsla {
    let hash = email.bytes().fold(2_166_136_261u32, |hash, byte| (hash ^ byte as u32).wrapping_mul(16_777_619));
    hsla((hash % 360) as f32 / 360., 0.45, 0.48, 1.)
}

pub(super) fn avatar(name: &str, email: &str, size: Pixels) -> Div {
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
pub(super) fn graph_cell(row: GraphRow, lanes: usize, hollow: bool, background: Hsla) -> impl IntoElement {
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

pub(super) fn ref_chip(label: &RefLabel, lane: Hsla, cx: &App) -> impl IntoElement + use<> {
    let palette = theme::palette(cx);
    let (fill, text) = match label.kind {
        RefKind::Head => (lane, palette.panel),
        RefKind::Local => (lane.opacity(0.18), lane),
        RefKind::Remote => (palette.field, palette.text_muted),
        RefKind::Tag => (palette.amber.opacity(0.18), palette.amber),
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
        .text_size(ui::kit::tokens::text_ui_sm(cx))
        .when(matches!(label.kind, RefKind::Head | RefKind::Local), |chip| chip.child(ui::mirai_icon("branch").size(px(11.)).text_color(text)))
        .child(div().truncate().child(label.name.clone()))
}
