//! The workbench's MainThread* side that needs no window: storage, secrets, settings, commands and context keys,
//! answered on the session thread. Everything the window must answer goes to the UI sink (`ui.rs`).

pub mod commands;
pub mod configuration;
mod dispatch;
pub mod secrets;
pub mod services;
pub mod storage;
pub mod ui;
pub mod file_search;
pub mod workspace_edit;

use std::path::Path;

use serde_json::{Map, Value};

use crate::rpc::Reply;

pub use commands::{ExtensionState, SharedState};
pub use ui::{UiRequest, UiSink};

/// How a host request was answered.
pub enum Handled {
    Reply(Reply),
    /// A `{ $isError, name, message }` error.
    Error(Value),
    /// The answer comes later (`Session::reply_later`).
    Later,
}

/// The session's MainThread state.
pub struct MainThread {
    pub storage: storage::Storage,
    pub secrets: secrets::Secrets,
    pub settings: configuration::Settings,
    pub shared: SharedState,
    pub ui: Option<UiSink>,
}

impl MainThread {
    pub fn new(user_data: &Path, workspace_id: Option<&str>, settings: &Map<String, Value>, shared: SharedState, ui: Option<UiSink>) -> Self {
        MainThread {
            storage: storage::Storage::new(user_data, workspace_id),
            secrets: secrets::Secrets::load(user_data),
            settings: configuration::Settings::load(user_data, settings),
            shared,
            ui,
        }
    }

    /// For tests and the probe: no files written outside a temp folder, no UI.
    pub fn detached() -> Self {
        let folder = std::env::temp_dir().join("mirai-exthost-detached");
        MainThread::new(&folder, None, &Map::new(), SharedState::default(), None)
    }
}

/// A `FileSystemError`-style error the host turns into an exception.
pub fn error(name: &str, message: &str) -> Value {
    serde_json::json!({ "$isError": true, "name": name, "message": message, "stack": "" })
}
