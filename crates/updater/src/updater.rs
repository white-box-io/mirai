//! Mirai auto-update through Velopack releases on GitHub.
//!
//! An installed (Velopack) app checks 30 seconds after start, then every 6 hours.
//! `auto` downloads in the background, `notify` only reports `UpdateAvailable` and
//! downloads when `restart_to_update` is called, `off` does nothing.
//! A portable exe is not a Velopack install: every call is a quiet no-op that
//! reports `NotInstalled` and never `UpToDate`.

mod events;
mod mode;
mod scheduler;
mod state;

#[cfg(test)]
mod tests;

use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use velopack::sources::GithubSource;
use velopack::UpdateManager;

pub use events::UpdateEvent;
pub use mode::UpdateMode;

/// Mirai's GitHub releases feed.
pub const REPO_URL: &str = "https://github.com/white-box-io/mirai";

/// First automatic check after startup.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(30);

/// Time between automatic checks after the first one.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Starts auto-updates with the `updates` setting value and an event callback.
///
/// Safe to call again to change the mode or callback; only one worker runs.
pub fn start(mode: UpdateMode, on_event: impl Fn(UpdateEvent) + Send + Sync + 'static) {
    let events = Arc::new(on_event);
    let mut guard = state::lock();
    guard.mode = mode;
    guard.events = Some(events);

    if guard.started {
        let wake = guard.installed && mode != UpdateMode::Off;
        drop(guard);
        if wake {
            state::trigger_worker();
        }
        return;
    }
    guard.started = true;

    match UpdateManager::new(GithubSource::new(REPO_URL, None, false), None, None) {
        Ok(manager) => {
            guard.manager = Some(manager);
            guard.installed = true;
        }
        Err(_) => {
            guard.installed = false;
        }
    }
    let installed = guard.installed;
    if !installed {
        drop(guard);
        state::emit(UpdateEvent::NotInstalled);
        return;
    }

    let (sender, receiver) = mpsc::channel();
    guard.sender = Some(sender);
    drop(guard);
    scheduler::spawn(receiver);
}

/// Asks the background worker to check right now. Returns at once.
pub fn check_now() {
    let (installed, mode) = {
        let guard = state::lock();
        (guard.installed, guard.mode)
    };
    if !installed {
        state::emit(UpdateEvent::NotInstalled);
        return;
    }
    if mode == UpdateMode::Off {
        return;
    }
    state::trigger_worker();
}

/// Applies the downloaded update and restarts Mirai.
///
/// If nothing is downloaded yet (for example in `notify` mode), a background
/// thread checks, downloads, reports the events and then restarts.
pub fn restart_to_update() {
    let (installed, manager, pending, mode) = {
        let guard = state::lock();
        (
            guard.installed,
            guard.manager.clone(),
            guard.pending.clone(),
            guard.mode,
        )
    };
    if !installed {
        state::emit(UpdateEvent::NotInstalled);
        return;
    }
    let Some(manager) = manager else {
        state::emit(UpdateEvent::NotInstalled);
        return;
    };
    if mode == UpdateMode::Off {
        return;
    }

    let pending = pending.or_else(|| manager.get_update_pending_restart());
    if let Some(asset) = pending {
        scheduler::apply(&manager, &asset);
        return;
    }

    let _ = thread::Builder::new()
        .name("mirai-update-restart".to_string())
        .spawn(move || scheduler::prepare_and_apply(manager));
}
