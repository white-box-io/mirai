//! Moving and resizing on the canvas: snap guides and corner handles. All in design mm.

use crate::bounds::layer_frame;
use crate::document::{Document, Frame};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    /// How far to nudge the frame so it sits on the guide.
    pub dx: f32,
    pub dy: f32,
    pub vertical_guides: Vec<f32>,
    pub horizontal_guides: Vec<f32>,
}

/// Lines a moving item snaps to along one axis: the design edges and centre, and the other items' edges and centres.
fn targets(document: &Document, moving_id: u64, along_x: bool) -> Vec<f32> {
    let (width, height) = document.design_size();
    let extent = if along_x { width } else { height };
    let mut lines = vec![0.0, extent / 2.0, extent];
    for layer in document.layers.iter().filter(|layer| layer.id != moving_id && !layer.hidden) {
        let frame = layer_frame(layer);
        if along_x {
            lines.extend([frame.x, frame.center_x(), frame.x + frame.width]);
        } else {
            lines.extend([frame.y, frame.center_y(), frame.y + frame.height]);
        }
    }
    lines
}

/// The closest (delta, guide line) among the item's three lines and the targets, within the threshold.
fn best_snap(item_lines: [f32; 3], lines: &[f32], threshold: f32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    for item_line in item_lines {
        for target in lines {
            let delta = target - item_line;
            if delta.abs() <= threshold && best.is_none_or(|(current, _)| delta.abs() < current.abs()) {
                best = Some((delta, *target));
            }
        }
    }
    best
}

pub fn snap_move(document: &Document, moving_id: u64, frame: Frame, threshold: f32) -> Snap {
    let mut snap = Snap::default();
    if let Some((delta, line)) = best_snap([frame.x, frame.center_x(), frame.x + frame.width], &targets(document, moving_id, true), threshold) {
        snap.dx = delta;
        snap.vertical_guides.push(line);
    }
    if let Some((delta, line)) = best_snap([frame.y, frame.center_y(), frame.y + frame.height], &targets(document, moving_id, false), threshold) {
        snap.dy = delta;
        snap.horizontal_guides.push(line);
    }
    snap
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub const MIN_SIZE_MM: f32 = 3.0;

/// The frame after dragging a corner by (dx, dy). The opposite corner stays put. `keep_square` keeps the shape square.
pub fn resize_frame(frame: Frame, handle: Handle, dx: f32, dy: f32, keep_square: bool) -> Frame {
    let (left_side, top_side) = (matches!(handle, Handle::TopLeft | Handle::BottomLeft), matches!(handle, Handle::TopLeft | Handle::TopRight));
    let mut width = (if left_side { frame.width - dx } else { frame.width + dx }).max(MIN_SIZE_MM);
    let mut height = (if top_side { frame.height - dy } else { frame.height + dy }).max(MIN_SIZE_MM);
    if keep_square {
        let side = width.max(height);
        (width, height) = (side, side);
    }
    let x = if left_side { frame.x + frame.width - width } else { frame.x };
    let y = if top_side { frame.y + frame.height - height } else { frame.y };
    Frame { x, y, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{ShapeKind, default_shape_kind};

    #[test]
    fn centre_of_page_attracts() {
        let mut document = Document::default();
        let id = document.add_layer(default_shape_kind(ShapeKind::Rectangle), Frame::new(0.0, 0.0, 40.0, 40.0));
        let snap = snap_move(&document, id, Frame::new(84.0, 10.0, 40.0, 40.0), 2.0);
        assert!((snap.dx - 1.0).abs() < 1e-4);
        assert_eq!(snap.vertical_guides, vec![105.0]);
    }

    #[test]
    fn other_items_centres_attract_and_far_items_do_not() {
        let mut document = Document::default();
        let other = document.add_layer(default_shape_kind(ShapeKind::Rectangle), Frame::new(20.0, 100.0, 20.0, 20.0));
        let moving = document.add_layer(default_shape_kind(ShapeKind::Rectangle), Frame::new(0.0, 0.0, 10.0, 10.0));
        let near = snap_move(&document, moving, Frame::new(25.0, 50.0, 10.0, 10.0), 1.5);
        assert_eq!(near.dx, 0.0);
        assert!(near.vertical_guides.contains(&30.0));
        let far = snap_move(&document, moving, Frame::new(60.0, 60.0, 10.0, 10.0), 1.5);
        assert!(far.vertical_guides.is_empty());
        let _ = other;
    }

    #[test]
    fn corner_resize_keeps_opposite_corner() {
        let frame = Frame::new(10.0, 10.0, 50.0, 50.0);
        let grown = resize_frame(frame, Handle::BottomRight, 10.0, 5.0, false);
        assert_eq!((grown.x, grown.y, grown.width, grown.height), (10.0, 10.0, 60.0, 55.0));
        let shrunk = resize_frame(frame, Handle::TopLeft, 10.0, 10.0, true);
        assert_eq!((shrunk.x, shrunk.y, shrunk.width), (20.0, 20.0, 40.0));
        assert!(resize_frame(frame, Handle::BottomRight, -100.0, -100.0, false).width >= MIN_SIZE_MM);
    }
}
