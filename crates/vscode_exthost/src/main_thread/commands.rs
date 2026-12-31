//! What extensions registered that the window reads: their commands, the context keys they set with `setContext`,
//! and the schemes of their text content providers. Shared between the session thread and the UI.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde_json::Value;

#[derive(Default, Debug)]
pub struct ExtensionState {
    /// Command ids an extension registered (`vscode.commands.registerCommand`).
    pub commands: BTreeSet<String>,
    /// Context keys extensions set (`setContext`), read by `when` clauses.
    pub context: HashMap<String, Value>,
    /// `config.<section.key>` for every setting (defaults and the user's values), read by `when` clauses such as
    /// Gemini Code Assist's `config.geminicodeassist.enable`. Kept apart from `context` so a host restart keeps it.
    pub config: HashMap<String, Value>,
    /// `$registerTextContentProvider(handle, scheme)`: scheme by handle.
    pub content_providers: HashMap<u32, String>,
    /// File systems, task providers and the other services extensions registered (`services/`).
    pub services: super::services::Services,
    /// Lowercase ids of extensions with a `registerUriHandler`, so the window knows which host takes a `mirai://` link.
    pub uri_handlers: HashSet<String>,
    /// Bumped on every change, so the UI knows when to read again.
    pub version: u64,
}

impl ExtensionState {
    fn changed(&mut self) {
        self.version += 1;
    }

    pub fn register_command(&mut self, id: &str) {
        if self.commands.insert(id.to_owned()) {
            self.changed();
        }
    }

    pub fn unregister_command(&mut self, id: &str) {
        if self.commands.remove(id) {
            self.changed();
        }
    }

    pub fn set_context(&mut self, key: &str, value: Value) {
        if value.is_null() {
            self.context.remove(key);
        } else {
            self.context.insert(key.to_owned(), value);
        }
        self.changed();
    }

    /// Replaces the `config.*` keys (see `crate::config::context_keys`).
    pub fn set_config(&mut self, config: HashMap<String, Value>) {
        if self.config != config {
            self.config = config;
            self.changed();
        }
    }

    /// Context keys and `config.*` keys together, for evaluating `when` clauses.
    pub fn when_context(&self) -> HashMap<String, Value> {
        let mut keys = self.config.clone();
        keys.extend(self.context.iter().map(|(key, value)| (key.clone(), value.clone())));
        keys
    }

    /// The handle of the provider for `scheme`, if one is registered.
    pub fn content_provider_for(&self, scheme: &str) -> Option<u32> {
        self.content_providers.iter().find(|(_, registered)| registered.as_str() == scheme).map(|(handle, _)| *handle)
    }

    pub fn set_uri_handler(&mut self, extension_id: &str, registered: bool) {
        if registered {
            self.uri_handlers.insert(extension_id.to_lowercase());
        } else {
            self.uri_handlers.remove(&extension_id.to_lowercase());
        }
    }

    /// The host restarted: what its extensions registered is gone.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.context.clear();
        self.content_providers.clear();
        self.services = Default::default();
        self.uri_handlers.clear();
        self.changed();
    }
}

pub type SharedState = Arc<Mutex<ExtensionState>>;

/// Commands every VS Code has that extensions call through `executeCommand`; the window answers them.
pub const BUILT_IN_COMMANDS: &[&str] = &[
    "setContext",
    "vscode.open",
    "vscode.diff",
    "vscode.openFolder",
    "vscode.openWith",
    "workbench.action.openSettings",
    "workbench.action.reloadWindow",
    "workbench.action.closeActiveEditor",
    "workbench.view.extension",
    "workbench.action.focusSideBar",
    "workbench.action.focusAuxiliaryBar",
    "workbench.action.terminal.focus",
    "revealInExplorer",
    "revealFileInOS",
    "editor.action.formatDocument",
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn context_keys_set_and_clear() {
        let mut state = ExtensionState::default();
        state.set_context("claude-code:on", json!(true));
        assert_eq!(state.context["claude-code:on"], json!(true));
        state.set_context("claude-code:on", Value::Null);
        assert!(state.context.is_empty());
        assert_eq!(state.version, 2);
    }
}
