//! Looping animations ask for a new frame every tick. While the window is in the background nobody sees them,
//! so they hold still: no frames are requested until the window is active again.

use gpui_kit::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static WINDOW_ACTIVE: AtomicBool = AtomicBool::new(true);

pub fn set_window_active(active: bool) {
    WINDOW_ACTIVE.store(active, Ordering::Relaxed);
}

pub fn window_active() -> bool {
    WINDOW_ACTIVE.load(Ordering::Relaxed)
}

/// `make()` inside a view of its own (see `animated_view`): the loop redraws only that view, not its parent.
pub fn animate_in_own_view(cx: &mut App, key: impl Into<SharedString>, make: impl Fn() -> AnyElement + 'static) -> AnyElement {
    crate::animated_view::in_own_view(cx, key.into(), make)
}

/// `element` looping through `apply(element, 0..1)` every `cycle_ms`; held at the start while the window is inactive.
pub fn animate_while_active<E: IntoElement + 'static>(
    element: E,
    id: impl Into<ElementId>,
    cycle_ms: u64,
    apply: impl Fn(E, f32) -> E + 'static,
) -> AnyElement {
    if window_active() {
        element.with_animation(id, Animation::new(Duration::from_millis(cycle_ms)).repeat(), apply).into_any_element()
    } else {
        apply(element, 0.).into_any_element()
    }
}
