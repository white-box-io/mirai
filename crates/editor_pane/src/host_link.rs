//! The one shared link from the editor to VS Code's extension host. It starts lazily (see `host_start`) and stays off
//! when the host bundle, Node or the extensions are missing; the editor then keeps using its own formatters.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use vscode_exthost::docs::sync::DocumentSync;
use vscode_exthost::features::formatting::Formatting;
use vscode_exthost::features::registry::SharedRegistry;
use vscode_exthost::supervisor::Supervisor;

use crate::host_edits::Snapshot;

/// `MIRAI_EXTHOST_TRACE` set: host steps print timings to stderr.
pub(crate) fn trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("MIRAI_EXTHOST_TRACE").is_some())
}

/// The editor's text of every document the host has, by document key. The supervisor thread reads it to resend
/// documents after a host restart, so it is a copy that never waits on the UI.
pub(crate) type Snapshots = Arc<RwLock<HashMap<String, Snapshot>>>;

pub(crate) struct RunningHost {
    pub supervisor: Supervisor,
    pub docs: DocumentSync,
    pub formatting: Formatting,
    pub registry: SharedRegistry,
}

pub(crate) enum LinkState {
    /// Nothing asked for the host yet.
    Idle,
    /// Finding Node, the bundle and the extensions on a background thread.
    Preparing,
    Running(Box<RunningHost>),
    /// Missing bundle, Node or extensions, or stopped: the old formatters run.
    Unavailable,
}

pub(crate) struct HostLink {
    pub state: LinkState,
    pub snapshots: Snapshots,
}

impl Default for HostLink {
    fn default() -> Self {
        HostLink { state: LinkState::Idle, snapshots: Snapshots::default() }
    }
}

impl HostLink {
    pub fn running(&self) -> Option<&RunningHost> {
        match &self.state {
            LinkState::Running(running) => Some(running),
            _ => None,
        }
    }

    pub fn version_of(&self, key: &str) -> Option<u64> {
        self.snapshots.read().ok()?.get(key).map(|snapshot| snapshot.version_id)
    }

    /// Ends the host; the supervisor waits up to 5 s for it to exit.
    pub fn stop(&mut self) {
        self.state = LinkState::Unavailable;
    }
}

/// A tab's document in the host. Dropping it (the tab closes) tells the host.
pub(crate) struct HostDoc {
    docs: DocumentSync,
    snapshots: Snapshots,
    pub key: String,
}

impl HostDoc {
    pub fn open(docs: &DocumentSync, snapshots: &Snapshots, uri: vscode_exthost::docs::uri::DocUri, language_id: &str, text: String, is_dirty: bool) -> HostDoc {
        let key = uri.key();
        docs.open(uri, language_id, &text, 1, is_dirty);
        if let Ok(mut all) = snapshots.write() {
            all.insert(key.clone(), Snapshot::new(text, 1));
        }
        HostDoc { docs: docs.clone(), snapshots: snapshots.clone(), key }
    }
}

impl Drop for HostDoc {
    fn drop(&mut self) {
        self.docs.close(&self.key);
        if let Ok(mut all) = self.snapshots.write() {
            all.remove(&self.key);
        }
    }
}
