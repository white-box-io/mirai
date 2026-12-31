//! Debuggers VS Code extensions bring (Java, Python, MuleSoft's `mule-xml-debugger` and any other
//! `contributes.debuggers`): Mirai's debugger starts them through the shared extension host, and an extension's
//! `vscode.debug.startDebugging` and `stopDebugging` go to the workspace's Run and Debug view.

use std::path::Path;

use gpui_kit::*;
use serde_json::Value;
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::main_thread::services::debug as host_debug;

pub use host_debug::{AdapterEvent, Route as AdapterEvents};

use crate::{ExtHost, ExtHostEvent};

/// A running adapter an extension brought.
pub struct DebugAdapterLink {
    adapter: host_debug::ExtensionAdapter,
}

impl DebugAdapterLink {
    /// Sends a DAP message to the adapter.
    pub fn send(&self, message: &Value) {
        self.adapter.send(message);
    }

    /// Stops the adapter.
    pub fn stop(&self) {
        self.adapter.stop();
    }
}

/// The adapter an extension of the shared host brings for `config["type"]`, started for `folder`; blocks, so run it
/// off the UI thread. `None` when no extension brings that type, `Some(Ok(None))` when the extension cancelled the
/// launch, else the adapter and the configuration to launch with (as the extension resolved it).
pub fn start_debug_adapter(config: &Value, folder: &Path, on_event: AdapterEvents) -> Option<Result<Option<(DebugAdapterLink, Value)>, String>> {
    let linked = vscode_exthost::app_host::app_host().linked()?;
    let kind = config["type"].as_str()?;
    if !host_debug::handles_type(&linked, kind) {
        return None;
    }
    Some(host_debug::start_adapter(&linked, config, folder, on_event).map(|found| found.map(|(adapter, config)| (DebugAdapterLink { adapter }, config))))
}

impl ExtHost {
    pub(crate) fn handle_debug_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        match request.method.as_str() {
            // (folder, nameOrConfig, options): a launch.json name or a whole configuration.
            "$startDebugging" => cx.emit(ExtHostEvent::StartDebugging { req: request.req, config: request.json(1) }),
            "$stopDebugging" => cx.emit(ExtHostEvent::StopDebugging { req: request.req }),
            _ => self.reply(request.req, Value::Null),
        }
    }

    /// Whether an installed extension brings a debugger for `kind` (`contributes.debuggers`, or one it registered).
    pub fn handles_debug_type(&self, kind: &str) -> bool {
        let contributed = self.extensions.iter().any(|extension| extension.description["contributes"]["debuggers"].as_array().is_some_and(|debuggers| debuggers.iter().any(|debugger| debugger["type"] == kind)));
        contributed || self.link().is_some_and(|linked| host_debug::handles_type(&linked, kind))
    }
}
