//! The painted-elements list and the app-state hook. Main thread only (GPUI paints there).

use gpui::{App, Bounds, Element, FocusHandle, Pixels, Styled, Window, canvas};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static RECORDING: AtomicBool = AtomicBool::new(false);

pub fn set_recording(on: bool) {
    RECORDING.store(on, Ordering::Relaxed);
    if !on {
        ENTRIES.with(|entries| entries.borrow_mut().clear());
    }
}

pub fn is_recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct ProbeEntry {
    pub id: String,
    pub kind: &'static str,
    pub label: String,
    /// x, y, width, height in window pixels.
    pub bounds: [f32; 4],
    pub focused: bool,
    seen: Instant,
}

type StateProvider = Box<dyn Fn(&mut Window, &mut App) -> Value>;

thread_local! {
    static ENTRIES: RefCell<HashMap<String, ProbeEntry>> = RefCell::new(HashMap::new());
    static STATE_PROVIDER: RefCell<Option<StateProvider>> = const { RefCell::new(None) };
}

pub(crate) fn probe_canvas(id: String, kind: &'static str, label: String, focus_handle: Option<FocusHandle>) -> impl Element {
    canvas(
        |bounds, _, _| bounds,
        move |_, bounds: Bounds<Pixels>, window, _| {
            if !is_recording() {
                return;
            }
            let focused = focus_handle.as_ref().is_some_and(|handle| handle.is_focused(window));
            let entry = ProbeEntry {
                id: id.clone(),
                kind,
                label,
                bounds: [bounds.origin.x.into(), bounds.origin.y.into(), bounds.size.width.into(), bounds.size.height.into()],
                focused,
                seen: Instant::now(),
            };
            ENTRIES.with(|entries| entries.borrow_mut().insert(id, entry));
        },
    )
    .absolute()
    .size_full()
}

/// Entries painted at or after `since`: what is on screen now when `since` was taken before a full redraw.
pub fn entries_since(since: Instant) -> Vec<ProbeEntry> {
    ENTRIES.with(|entries| {
        let mut visible: Vec<ProbeEntry> = entries.borrow().values().filter(|entry| entry.seen >= since).cloned().collect();
        entries.borrow_mut().retain(|_, entry| entry.seen >= since);
        visible.sort_by(|left, right| left.bounds[1].total_cmp(&right.bounds[1]).then(left.bounds[0].total_cmp(&right.bounds[0])));
        visible
    })
}

/// The app registers one function that describes its state (open panel, selected thread, dialogs, notices).
pub fn set_state_provider(provider: impl Fn(&mut Window, &mut App) -> Value + 'static) {
    STATE_PROVIDER.with(|slot| *slot.borrow_mut() = Some(Box::new(provider)));
}

pub fn state_snapshot(window: &mut Window, cx: &mut App) -> Value {
    STATE_PROVIDER.with(|slot| slot.borrow().as_ref().map_or(Value::Null, |provider| provider(window, cx)))
}
