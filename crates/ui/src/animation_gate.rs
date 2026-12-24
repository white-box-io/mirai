//! Looping animations ask for a new frame every tick. While every Mirai window is in the background nobody sees
//! them, so they hold still: no frames are requested until a window is active again.

use gpui_kit::*;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

static WINDOW_ACTIVE: AtomicBool = AtomicBool::new(true);

static ACTIVE_WINDOWS: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(Mutex::default);

pub fn set_window_active(window: WindowId, active: bool) {
    let mut active_windows = ACTIVE_WINDOWS.lock().unwrap_or_else(PoisonError::into_inner);
    let any_active = update_active_windows(&mut active_windows, window.as_u64(), active);
    WINDOW_ACTIVE.store(any_active, Ordering::Relaxed);
}

/// A closed window no longer counts as in front.
pub fn forget_window(window: WindowId) {
    set_window_active(window, false);
}

/// Adds or removes the window; true while any window is left in front.
fn update_active_windows(active_windows: &mut HashSet<u64>, window: u64, active: bool) -> bool {
    if active {
        active_windows.insert(window);
    } else {
        active_windows.remove(&window);
    }
    !active_windows.is_empty()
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

#[cfg(test)]
mod tests {
    use super::update_active_windows;

    #[::core::prelude::v1::test]
    fn stays_active_while_any_window_is_in_front() {
        let mut active_windows = std::collections::HashSet::new();
        assert!(update_active_windows(&mut active_windows, 1, true));
        assert!(update_active_windows(&mut active_windows, 2, true));
        assert!(update_active_windows(&mut active_windows, 1, false));
        assert!(!update_active_windows(&mut active_windows, 2, false));
    }
}
