//! Mirai patch: where this frame's popups, menus and tooltips were placed.
//!
//! A native child window (the Browser pane's WebView2) always paints above GPUI, so the app needs to know
//! which window areas an overlay covers. Every popup resolves its position in [`crate::Positioner`], which
//! records it here; the app reads and clears the list once per frame with [`take_frame`].

use std::cell::RefCell;

use gpui::{App, Bounds, Canvas, Pixels, Styled as _, Window, canvas};

/// A window area in logical pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct OverlayRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

thread_local! {
    static FRAME: RefCell<Vec<OverlayRect>> = const { RefCell::new(Vec::new()) };
}

pub fn record(bounds: Bounds<Pixels>) {
    let rect = OverlayRect { x: f32::from(bounds.origin.x), y: f32::from(bounds.origin.y), width: f32::from(bounds.size.width), height: f32::from(bounds.size.height) };
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        if !frame.contains(&rect) {
            frame.push(rect);
        }
    });
}

/// The areas recorded since the last call, in window coordinates.
pub fn take_frame() -> Vec<OverlayRect> {
    FRAME.with(|frame| std::mem::take(&mut *frame.borrow_mut()))
}

/// An invisible element that records the area it fills. Put it inside popups that do not use a `Positioner`.
pub fn probe() -> Canvas<()> {
    canvas(|bounds, _: &mut Window, _: &mut App| record(bounds), |_, _, _, _| {}).absolute().size_full()
}
