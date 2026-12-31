//! The workbench services big extensions register with beyond commands: file systems, task providers (more in the
//! files beside this one). The session thread keeps what they register in `Services`, which the window reads through
//! `ExtensionState::services`; calls only the window can answer go to the UI sink.

pub mod custom_editors;
pub mod debug;
pub mod file_system;
pub mod tasks;
pub mod testing;

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use serde_json::Value;

use super::Handled;
use crate::rpc::{Arg, VSBUFFER_KEY};
use crate::session::Session;

/// What extensions registered with the services of this file's modules. Emptied when the host restarts.
#[derive(Default, Debug, Clone)]
pub struct Services {
    /// `registerFileSystemProvider`: the provider by its handle.
    pub file_systems: BTreeMap<u32, file_system::FileSystemProvider>,
    /// `registerTaskProvider`: the task type by the provider's handle.
    pub task_providers: BTreeMap<u32, String>,
    /// `$registerSupportedExecutions`: custom, shell and process executions the host can make.
    pub task_executions: tasks::SupportedExecutions,
    /// `$registerDebugTypes`: the debug types extensions contribute (`contributes.debuggers`).
    pub debug_types: BTreeSet<String>,
    /// `registerDebugConfigurationProvider`: the provider by its handle.
    pub debug_config_providers: BTreeMap<u32, debug::DebugConfigProvider>,
    /// `registerDebugAdapterDescriptorFactory`: the debug type by the factory's handle.
    pub debug_adapter_factories: BTreeMap<u32, String>,
    /// Test controllers, their tests and the results of their runs.
    pub tests: testing::TestModel,
    /// `registerCustomEditorProvider`: the provider by view type.
    pub custom_editors: custom_editors::Providers,
    /// Custom documents with unsaved edits (`custom_editors::document_key`).
    pub custom_editor_dirty: custom_editors::Dirty,
}

impl Services {
    /// The handle of the provider registered for `scheme`.
    pub fn file_system_for(&self, scheme: &str) -> Option<u32> {
        self.file_systems.iter().find(|(_, provider)| provider.scheme == scheme).map(|(handle, _)| *handle)
    }
}

/// The proxies whose calls `Session::handle_service` takes.
pub fn handles(proxy: &str) -> bool {
    matches!(proxy, "MainThreadFileSystem" | "MainThreadTask" | "MainThreadDebugService" | "MainThreadTesting" | "MainThreadCustomEditors")
}

impl Session {
    /// The answer for a services call, or `None` to log it as not supported.
    pub(crate) fn handle_service(&mut self, req: u32, proxy: &'static str, method: &str, args: &[Arg]) -> Option<Handled> {
        match proxy {
            "MainThreadFileSystem" => self.handle_file_system(req, method, args),
            "MainThreadTask" => self.handle_task(req, method, args),
            "MainThreadDebugService" => self.handle_debug(req, method, args),
            "MainThreadTesting" => self.handle_testing(req, method, args),
            "MainThreadCustomEditors" => self.handle_custom_editors(req, method, args),
            _ => None,
        }
    }

    /// Changes `Services` and tells the window to read it again.
    pub(crate) fn change_services(&mut self, change: impl FnOnce(&mut Services)) {
        let mut shared = self.main.shared.lock().unwrap();
        change(&mut shared.services);
        shared.version += 1;
    }

    /// Sends `proxy.method` to the host for the host request `req`; the host's answer goes back to `req` as it is.
    pub(crate) fn relay(&mut self, req: u32, proxy: &str, method: &str, args: Vec<Value>) -> Handled {
        let ours = self.send_values(proxy, method, args);
        self.relays.insert(ours, req);
        Handled::Later
    }
}

/// Argument `index` as JSON; `Null` when it is missing, binary or undefined.
pub(crate) fn json_arg(args: &[Arg], index: usize) -> Value {
    match args.get(index) {
        Some(Arg::Json(value)) => value.clone(),
        Some(Arg::JsonWithBuffers { json, .. }) => json.clone(),
        _ => Value::Null,
    }
}

pub(crate) fn str_arg(args: &[Arg], index: usize) -> String {
    json_arg(args, index).as_str().unwrap_or_default().to_owned()
}

pub(crate) fn u32_arg(args: &[Arg], index: usize) -> u32 {
    json_arg(args, index).as_u64().unwrap_or_default() as u32
}

/// Argument `index` as the JSON `send_values` takes back: a VSBuffer as `{"$vsbuffer": base64}`.
pub(crate) fn passed_on(args: &[Arg], index: usize) -> Value {
    match args.get(index) {
        Some(Arg::Buffer(bytes)) => buffer_value(bytes),
        _ => json_arg(args, index),
    }
}

/// `bytes` as a VSBuffer in the JSON of a host call.
pub(crate) fn buffer_value(bytes: &[u8]) -> Value {
    let mut value = serde_json::Map::new();
    value.insert(VSBUFFER_KEY.to_owned(), Value::String(base64::engine::general_purpose::STANDARD.encode(bytes)));
    Value::Object(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn buffers_are_passed_on_as_marked_base64() {
        let args = vec![Arg::Json(json!(7)), Arg::Buffer(vec![1, 2])];
        assert_eq!(passed_on(&args, 0), json!(7));
        assert_eq!(passed_on(&args, 1), json!({ "$vsbuffer": "AQI=" }));
        assert_eq!(Arg::from_value(passed_on(&args, 1)), Arg::Buffer(vec![1, 2]));
        assert_eq!(passed_on(&args, 5), Value::Null);
    }

    #[test]
    fn providers_are_found_by_scheme() {
        let mut services = Services::default();
        services.file_systems.insert(4, file_system::FileSystemProvider { scheme: "mule".into(), capabilities: 2, readonly: false });
        assert_eq!(services.file_system_for("mule"), Some(4));
        assert_eq!(services.file_system_for("file"), None);
    }
}
