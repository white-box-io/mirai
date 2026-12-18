//! Background check/download thread and the apply step.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;

use velopack::{UpdateCheck, UpdateManager, VelopackAsset};

use crate::state::{self, CHECK_QUEUED};
use crate::{CHECK_INTERVAL, FIRST_CHECK_DELAY, UpdateEvent, UpdateMode};

/// Starts the one background thread that checks after 30s and then every 6h.
pub fn spawn(receiver: Receiver<()>) {
    let _ = thread::Builder::new()
        .name("mirai-updater".to_string())
        .spawn(move || loop_worker(receiver));
}

fn loop_worker(receiver: Receiver<()>) {
    let mut wait = FIRST_CHECK_DELAY;
    loop {
        let mode = state::lock().mode;
        if mode == UpdateMode::Off {
            if receiver.recv().is_err() {
                return;
            }
        } else if let Err(error) = receiver.recv_timeout(wait) {
            if error == RecvTimeoutError::Disconnected {
                return;
            }
        }
        CHECK_QUEUED.store(false, Ordering::Release);

        let mode = state::lock().mode;
        if mode == UpdateMode::Off {
            wait = FIRST_CHECK_DELAY;
            continue;
        }
        run_check();
        wait = CHECK_INTERVAL;
    }
}

fn run_check() {
    let (mode, manager) = {
        let guard = state::lock();
        if guard.mode == UpdateMode::Off {
            return;
        }
        match guard.manager.clone() {
            Some(manager) => (guard.mode, manager),
            None => return,
        }
    };

    if let Some(asset) = manager.get_update_pending_restart() {
        let already_known = {
            let mut guard = state::lock();
            let same = guard
                .pending
                .as_ref()
                .is_some_and(|pending| pending.Version == asset.Version);
            guard.pending = Some(asset.clone());
            same
        };
        if !already_known {
            state::emit(UpdateEvent::Downloaded {
                version: asset.Version,
            });
        }
        return;
    }

    match manager.check_for_updates() {
        Ok(UpdateCheck::UpdateAvailable(info)) => {
            let target = info.TargetFullRelease.clone();
            let version = target.Version.clone();
            state::emit(UpdateEvent::UpdateAvailable {
                version: version.clone(),
            });
            if mode != UpdateMode::Auto {
                return;
            }
            match manager.download_updates(&info, None) {
                Ok(()) => {
                    state::lock().pending = Some(target);
                    state::emit(UpdateEvent::Downloaded { version });
                }
                Err(error) => state::emit(UpdateEvent::Failed {
                    reason: error.to_string(),
                }),
            }
        }
        Ok(UpdateCheck::NoUpdateAvailable) | Ok(UpdateCheck::RemoteIsEmpty) => {
            state::emit(UpdateEvent::UpToDate);
        }
        Err(error) => state::emit(UpdateEvent::Failed {
            reason: error.to_string(),
        }),
    }
}

/// Checks and downloads now (for a notify-mode restart button), then applies.
pub fn prepare_and_apply(manager: UpdateManager) {
    match manager.check_for_updates() {
        Ok(UpdateCheck::UpdateAvailable(info)) => {
            let target = info.TargetFullRelease.clone();
            let version = target.Version.clone();
            state::emit(UpdateEvent::UpdateAvailable {
                version: version.clone(),
            });
            match manager.download_updates(&info, None) {
                Ok(()) => {
                    state::lock().pending = Some(target.clone());
                    state::emit(UpdateEvent::Downloaded { version });
                    apply(&manager, &target);
                }
                Err(error) => state::emit(UpdateEvent::Failed {
                    reason: error.to_string(),
                }),
            }
        }
        Ok(UpdateCheck::NoUpdateAvailable) | Ok(UpdateCheck::RemoteIsEmpty) => {
            state::emit(UpdateEvent::UpToDate);
        }
        Err(error) => state::emit(UpdateEvent::Failed {
            reason: error.to_string(),
        }),
    }
}

/// Applies a downloaded package and restarts Mirai.
pub fn apply(manager: &UpdateManager, asset: &VelopackAsset) {
    if let Err(error) = manager.apply_updates_and_restart(asset) {
        state::emit(UpdateEvent::Failed {
            reason: error.to_string(),
        });
    }
}
