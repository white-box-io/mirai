//! Shared updater state and the event callback.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use velopack::{UpdateManager, VelopackAsset};

use crate::{UpdateEvent, UpdateMode};

pub type EventCallback = Arc<dyn Fn(UpdateEvent) + Send + Sync + 'static>;

pub struct State {
    pub mode: UpdateMode,
    pub events: Option<EventCallback>,
    pub manager: Option<UpdateManager>,
    pub installed: bool,
    pub started: bool,
    pub sender: Option<Sender<()>>,
    pub pending: Option<VelopackAsset>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
pub static CHECK_QUEUED: AtomicBool = AtomicBool::new(false);

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        Mutex::new(State {
            mode: UpdateMode::Off,
            events: None,
            manager: None,
            installed: false,
            started: false,
            sender: None,
            pending: None,
        })
    })
}

/// Locks the shared state; a panic in one callback must not poison updates.
pub fn lock() -> MutexGuard<'static, State> {
    state().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Calls the app callback without holding the state lock.
pub fn emit(event: UpdateEvent) {
    let callback = lock().events.clone();
    if let Some(callback) = callback {
        callback(event);
    }
}

/// Wakes the background worker; repeated calls before it wakes are merged.
pub fn trigger_worker() {
    if CHECK_QUEUED.swap(true, Ordering::AcqRel) {
        return;
    }
    let sender = lock().sender.clone();
    let sent = sender.is_some_and(|sender| sender.send(()).is_ok());
    if !sent {
        CHECK_QUEUED.store(false, Ordering::Release);
    }
}
