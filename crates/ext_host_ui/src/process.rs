//! Which extension host process an `ExtHost` talks to: the app's shared one, or one of its own for an extension tab.

use std::sync::{Arc, Mutex, Weak};

use vscode_exthost::app_host::{AppHost, Linked, app_host};
use vscode_exthost::supervisor::Config;

/// The hosts of open extension tabs with the extension each runs, so removing an extension can stop them.
static TAB_HOSTS: Mutex<Vec<(String, Weak<AppHost>)>> = Mutex::new(Vec::new());

/// Stops the shared host and every open extension tab's host for `extension_id`, so its files can be deleted or
/// replaced and it starts none of its programs again meanwhile. Blocking (each host gets up to 5 s to exit): call it
/// off the UI thread. The caller starts the shared host again afterwards (`ExtHost::restart_current`).
pub fn stop_hosts_running(extension_id: &str) {
    app_host().stop();
    let tabs: Vec<Arc<AppHost>> = TAB_HOSTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .filter(|(id, _)| id.eq_ignore_ascii_case(extension_id))
        .filter_map(|(_, host)| host.upgrade())
        .collect();
    for host in tabs {
        host.stop();
    }
}

#[derive(Clone)]
pub(crate) enum HostProcess {
    Shared,
    Own(Arc<AppHost>),
}

impl HostProcess {
    /// A host of its own for the tab of `extension_id`.
    pub fn own(extension_id: &str) -> Self {
        let host = Arc::<AppHost>::default();
        let mut tabs = TAB_HOSTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        tabs.retain(|(_, host)| host.strong_count() > 0);
        tabs.push((extension_id.to_string(), Arc::downgrade(&host)));
        HostProcess::Own(host)
    }

    pub fn host(&self) -> &AppHost {
        match self {
            HostProcess::Shared => app_host(),
            HostProcess::Own(host) => host,
        }
    }

    /// Starts the host, stopping it first when it runs. Blocking: call it off the UI thread.
    pub fn start(&self, config: Config) -> Linked {
        if matches!(self, HostProcess::Shared) {
            // The editor shows the shared host's problems; a new host reports them again.
            vscode_exthost::features::diagnostics::clear_all();
        }
        self.host().start(config)
    }
}

impl Drop for crate::ExtHost {
    /// A closed tab stops its host. That waits for the process to exit, so it happens off the UI thread.
    fn drop(&mut self) {
        if let HostProcess::Own(host) = std::mem::replace(&mut self.process, HostProcess::Shared) {
            std::thread::spawn(move || drop(host));
        }
    }
}
