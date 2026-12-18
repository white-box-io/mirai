//! The app-wide update state. The first window starts the updater; every window shares one entity,
//! so a second window doesn't take the updater's events away from the first.

use futures::StreamExt as _;
use futures::channel::mpsc;
use updater::{UpdateEvent, UpdateMode};

use crate::gpui::*;

pub(crate) struct UpdateStatus {
    pub(crate) event: Option<UpdateEvent>,
    pub(crate) mode: UpdateMode,
    sender: mpsc::UnboundedSender<UpdateEvent>,
}

struct UpdateStatusHandle(Entity<UpdateStatus>);

impl Global for UpdateStatusHandle {}

impl UpdateStatus {
    /// The one shared status; made, and the updater started, on first use.
    pub(crate) fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(UpdateStatusHandle(status)) = cx.try_global::<UpdateStatusHandle>() {
            return status.clone();
        }
        let (sender, mut receiver) = mpsc::unbounded();
        let mode = saved_mode();
        let status = cx.new(|_| Self { event: None, mode, sender: sender.clone() });
        cx.set_global(UpdateStatusHandle(status.clone()));
        start(mode, sender);
        let weak = status.downgrade();
        // Events come from the updater's own thread; this waits for them without blocking the UI thread.
        cx.spawn(async move |cx| {
            while let Some(event) = receiver.next().await {
                let Some(status) = weak.upgrade() else { break };
                let _ = status.update(cx, |this, cx| {
                    if this.event.as_ref() != Some(&event) {
                        this.event = Some(event);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        status
    }
}

/// After the `update.mode` setting changes: restarts the updater with the saved mode.
pub(crate) fn apply_saved_mode(cx: &mut App) {
    let Some(status) = cx.try_global::<UpdateStatusHandle>().map(|handle| handle.0.clone()) else { return };
    let mode = saved_mode();
    status.update(cx, |this, cx| {
        if this.mode != mode {
            this.mode = mode;
            start(mode, this.sender.clone());
            cx.notify();
        }
    });
}

fn start(mode: UpdateMode, sender: mpsc::UnboundedSender<UpdateEvent>) {
    updater::start(mode, move |event| {
        let _ = sender.unbounded_send(event);
    });
}

fn saved_mode() -> UpdateMode {
    UpdateMode::parse(&agent::store::load_preferences().update_mode).unwrap_or(UpdateMode::Auto)
}

pub(crate) fn mode_name(mode: UpdateMode) -> &'static str {
    match mode {
        UpdateMode::Auto => "auto",
        UpdateMode::Notify => "notify",
        UpdateMode::Off => "off",
    }
}

pub(crate) fn event_label(event: &Option<UpdateEvent>) -> &'static str {
    match event {
        Some(UpdateEvent::UpToDate) => "Up to date",
        Some(UpdateEvent::UpdateAvailable { .. }) => "Update available",
        Some(UpdateEvent::Downloaded { .. }) => "Ready, restart to finish",
        Some(UpdateEvent::NotInstalled) => "Not installed from the installer, so updates are off",
        Some(UpdateEvent::Failed { .. }) => "Update check failed",
        None => "Checking for updates…",
    }
}
