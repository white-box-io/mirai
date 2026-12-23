//! Which extension host process an `ExtHost` talks to: the app's shared one, or one of its own for an extension tab.

use std::sync::Arc;

use vscode_exthost::app_host::{AppHost, Linked, app_host};
use vscode_exthost::supervisor::Config;

#[derive(Clone)]
pub(crate) enum HostProcess {
    Shared,
    Own(Arc<AppHost>),
}

impl HostProcess {
    pub fn own() -> Self {
        HostProcess::Own(Arc::default())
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
