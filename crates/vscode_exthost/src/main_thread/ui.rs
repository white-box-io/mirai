//! Host requests only the window can answer (webviews, status bar, messages, editors, terminals). They go to a sink
//! the UI sets; the UI answers each one later through `HostHandle::reply` with the request's number.

use std::sync::Arc;

use crate::rpc::Arg;

/// One host request for the UI. `req` is set when the host waits for an answer: the UI must answer it exactly once,
/// with `HostHandle::reply`, or the extension that asked waits forever.
#[derive(Debug, Clone)]
pub struct UiRequest {
    pub req: Option<u32>,
    pub proxy: &'static str,
    pub method: String,
    pub args: Vec<Arg>,
}

impl UiRequest {
    /// Argument `index` as JSON; `Null` when it is missing or binary.
    pub fn json(&self, index: usize) -> serde_json::Value {
        match self.args.get(index) {
            Some(Arg::Json(value)) => value.clone(),
            Some(Arg::JsonWithBuffers { json, .. }) => json.clone(),
            _ => serde_json::Value::Null,
        }
    }

    pub fn str(&self, index: usize) -> String {
        self.json(index).as_str().unwrap_or_default().to_owned()
    }

    /// Argument `index` as bytes (a VSBuffer).
    pub fn bytes(&self, index: usize) -> Option<&[u8]> {
        match self.args.get(index) {
            Some(Arg::Buffer(bytes)) => Some(bytes),
            _ => None,
        }
    }
}

/// Where UI requests go. Runs on the session thread: it must only queue the request, never wait.
pub type UiSink = Arc<dyn Fn(UiRequest) + Send + Sync>;

/// The proxies whose every request goes to the UI.
const UI_PROXIES: &[&str] = &[
    "MainThreadWebviews",
    "MainThreadWebviewPanels",
    "MainThreadWebviewViews",
    "MainThreadStatusBar",
    "MainThreadMessageService",
    "MainThreadQuickOpen",
    "MainThreadOutputService",
    "MainThreadClipboard",
    "MainThreadDialogs",
    "MainThreadProgress",
    "MainThreadTreeViews",
    "MainThreadTextEditors",
    "MainThreadDocuments",
];

/// Single methods of other proxies that go to the UI.
const UI_METHODS: &[(&str, &str)] = &[
    ("MainThreadBulkEdits", "$tryApplyWorkspaceEdit"),
    ("MainThreadFileSystemEventService", "$watch"),
    ("MainThreadFileSystemEventService", "$unwatch"),
    ("MainThreadWindow", "$openUri"),
    ("MainThreadTerminalService", "$createTerminal"),
    ("MainThreadTerminalService", "$show"),
    ("MainThreadTerminalService", "$hide"),
    ("MainThreadTerminalService", "$sendText"),
    ("MainThreadTerminalService", "$dispose"),
    ("MainThreadTerminalService", "$setEnvironmentVariableCollection"),
];

/// Whether `proxy.method` is the UI's to answer.
pub fn goes_to_ui(proxy: &str, method: &str) -> bool {
    UI_PROXIES.contains(&proxy) || UI_METHODS.iter().any(|(p, m)| *p == proxy && *m == method)
}

/// The host waits on the answer of every request except a few one-way ones; the UI answers all of them anyway.
pub fn wants_answer(_proxy: &str, _method: &str) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webviews_and_status_bar_go_to_the_ui() {
        assert!(goes_to_ui("MainThreadWebviews", "$setHtml"));
        assert!(goes_to_ui("MainThreadStatusBar", "$setEntry"));
        assert!(goes_to_ui("MainThreadTerminalService", "$createTerminal"));
        assert!(!goes_to_ui("MainThreadTerminalService", "$registerProcessSupport"));
        assert!(!goes_to_ui("MainThreadStorage", "$setValue"));
    }
}
