//! `MainThreadDebugService`: debuggers extensions bring (`contributes.debuggers`, `registerDebugAdapterDescriptorFactory`,
//! `registerDebugConfigurationProvider`), such as Java, Python or MuleSoft's. Mirai's debugger talks to such an adapter
//! through the host, as VS Code does: the host starts the adapter (`$startDASession`), Mirai's messages go in with
//! `$sendDAMessage`, and the adapter's come back as `$acceptDAMessage`. `vscode.debug.startDebugging` and
//! `stopDebugging` go to the window.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::{json_arg, str_arg, u32_arg};
use crate::app_host::Linked;
use crate::main_thread::workspace_edit::uri_path;
use crate::main_thread::{Handled, error};
use crate::rpc::{Arg, Reply};
use crate::session::{CallResult, Session};

/// One `registerDebugConfigurationProvider`.
#[derive(Debug, Clone, PartialEq)]
pub struct DebugConfigProvider {
    /// The debug type, or `*` for every type.
    pub kind: String,
    /// `DebugConfigurationProviderTriggerKind`: 1 initial, 2 dynamic.
    pub trigger: u64,
    pub provides: bool,
    pub resolves: bool,
    pub resolves_substituted: bool,
}

/// What an adapter running in the host sends Mirai.
#[derive(Debug, Clone, PartialEq)]
pub enum AdapterEvent {
    /// A DAP message, its `source.path`s already file paths again.
    Message(Value),
    Error(String),
    /// The adapter is gone (its exit code when it was a process).
    Exit(Option<i64>),
}

/// Where an adapter's events go.
pub type Route = Arc<dyn Fn(AdapterEvent) + Send + Sync>;

/// Adapters running in a host, by the handle Mirai gave them. Handles are unique across every host of the process.
static ROUTES: Mutex<Option<HashMap<u32, Route>>> = Mutex::new(None);
static NEXT_ADAPTER: AtomicU32 = AtomicU32::new(1);
static NEXT_SESSION: AtomicU32 = AtomicU32::new(1);

fn route(handle: u32, event: AdapterEvent) {
    let exit = matches!(event, AdapterEvent::Exit(_));
    let target = {
        let mut routes = ROUTES.lock().unwrap();
        let routes = routes.get_or_insert_with(HashMap::new);
        if exit { routes.remove(&handle) } else { routes.get(&handle).cloned() }
    };
    if let Some(target) = target {
        target(event);
    }
}

impl Session {
    pub(super) fn handle_debug(&mut self, req: u32, method: &str, args: &[Arg]) -> Option<Handled> {
        let empty = Some(Handled::Reply(Reply::Empty));
        match method {
            "$registerDebugTypes" => {
                let types: Vec<String> = json_arg(args, 0).as_array().into_iter().flatten().filter_map(|kind| kind.as_str().map(str::to_owned)).collect();
                self.change_services(|services| services.debug_types.extend(types));
                empty
            }
            "$registerDebugConfigurationProvider" => {
                let flag = |index: usize| json_arg(args, index) == true;
                let provider = DebugConfigProvider { kind: str_arg(args, 0), trigger: json_arg(args, 1).as_u64().unwrap_or(1), provides: flag(2), resolves: flag(3), resolves_substituted: flag(4) };
                let handle = u32_arg(args, 5);
                self.change_services(|services| drop(services.debug_config_providers.insert(handle, provider)));
                empty
            }
            "$unregisterDebugConfigurationProvider" => {
                let handle = u32_arg(args, 0);
                self.change_services(|services| drop(services.debug_config_providers.remove(&handle)));
                empty
            }
            "$registerDebugAdapterDescriptorFactory" => {
                let (kind, handle) = (str_arg(args, 0), u32_arg(args, 1));
                self.change_services(|services| drop(services.debug_adapter_factories.insert(handle, kind)));
                empty
            }
            "$unregisterDebugAdapterDescriptorFactory" => {
                let handle = u32_arg(args, 0);
                self.change_services(|services| drop(services.debug_adapter_factories.remove(&handle)));
                empty
            }
            "$acceptDAMessage" => {
                let mut message = json_arg(args, 1);
                uris_to_paths(&mut message);
                route(u32_arg(args, 0), AdapterEvent::Message(message));
                empty
            }
            "$acceptDAError" => {
                let text = format!("{}: {}", str_arg(args, 1), str_arg(args, 2));
                route(u32_arg(args, 0), AdapterEvent::Error(text));
                empty
            }
            "$acceptDAExit" => {
                route(u32_arg(args, 0), AdapterEvent::Exit(json_arg(args, 1).as_i64()));
                empty
            }
            "$startDebugging" | "$stopDebugging" => Some(self.forward_to_ui(req, "MainThreadDebugService", method, args)),
            "$customDebugAdapterRequest" => Some(Handled::Error(error("Error", "custom debug adapter requests are not supported yet"))),
            "$getDebugProtocolBreakpoint" => empty,
            // Session names, breakpoints set from extensions, the debug console and visualizers have no reader yet.
            "$sessionCached" | "$setDebugSessionName" | "$appendDebugConsole" | "$registerBreakpoints" | "$unregisterBreakpoints" | "$registerDebugVisualizer" | "$unregisterDebugVisualizer" | "$registerDebugVisualizerTree" | "$unregisterDebugVisualizerTree" => empty,
            _ => None,
        }
    }
}

/// An adapter an extension runs in the host, for one debug session.
pub struct ExtensionAdapter {
    linked: Linked,
    handle: u32,
    session: Value,
}

impl ExtensionAdapter {
    /// Sends a DAP message to the adapter.
    pub fn send(&self, message: &Value) {
        self.linked.handle.notify_values("ExtHostDebugService", "$sendDAMessage", &[json!(self.handle), message.clone()]);
    }

    /// Stops the adapter; extensions hear that the session ended.
    pub fn stop(&self) {
        self.linked.handle.notify_values("ExtHostDebugService", "$stopDASession", &[json!(self.handle)]);
        self.linked.handle.notify_values("ExtHostDebugService", "$acceptDebugSessionTerminated", &[self.session.clone()]);
        if let Some(routes) = ROUTES.lock().unwrap().as_mut() {
            routes.remove(&self.handle);
        }
    }
}

/// Whether an extension of `linked` brings a debugger for `kind`.
pub fn handles_type(linked: &Linked, kind: &str) -> bool {
    let shared = linked.shared.lock().unwrap();
    let services = &shared.services;
    services.debug_types.contains(kind) || services.debug_adapter_factories.values().any(|registered| registered == kind)
}

const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(20);
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(60);
/// The host starts the adapter process (a JVM can take a while).
const START_TIMEOUT: Duration = Duration::from_secs(90);

/// Starts the adapter an extension brings for `config["type"]`, as VS Code's debug service does: activates the
/// extension, lets its configuration providers resolve `config` (the host fills `${...}` variables in between), and
/// has the host start the adapter. Blocks; run it off the UI thread. `on_event` gets the adapter's messages.
/// Answers the adapter and the configuration to launch with; `Ok(None)` when a provider cancelled the launch.
pub fn start_adapter(linked: &Linked, config: &Value, folder: &Path, on_event: Route) -> Result<Option<(ExtensionAdapter, Value)>, String> {
    let kind = config["type"].as_str().unwrap_or_default().to_owned();
    for event in ["onDebug".to_owned(), format!("onDebugResolve:{kind}")] {
        let _ = call(linked, "ExtHostExtensionService", "$activateByEvent", json!([event, 0]), ACTIVATION_TIMEOUT);
    }
    let folder_uri = crate::scan::file_uri(folder);
    let providers: Vec<(u32, DebugConfigProvider)> = {
        let shared = linked.shared.lock().unwrap();
        shared.services.debug_config_providers.iter().filter(|(_, provider)| provider.kind == kind || provider.kind == "*").map(|(handle, provider)| (*handle, provider.clone())).collect()
    };
    let mut config = config.clone();
    for (handle, _) in providers.iter().filter(|(_, provider)| provider.resolves) {
        // The host adds the cancellation token itself (a call is cancellable).
        config = match call(linked, "ExtHostDebugService", "$resolveDebugConfiguration", json!([handle, folder_uri, config]), RESOLVE_TIMEOUT)? {
            Value::Null => return Ok(None),
            resolved => resolved,
        };
    }
    config = call(linked, "ExtHostDebugService", "$substituteVariables", json!([folder_uri, config]), RESOLVE_TIMEOUT)?;
    for (handle, _) in providers.iter().filter(|(_, provider)| provider.resolves_substituted) {
        config = match call(linked, "ExtHostDebugService", "$resolveDebugConfigurationWithSubstitutedVariables", json!([handle, folder_uri, config]), RESOLVE_TIMEOUT)? {
            Value::Null => return Ok(None),
            resolved => resolved,
        };
    }
    // A provider may hand the launch to another debugger (a Java project's "java" config started by a test runner).
    let kind = config["type"].as_str().unwrap_or(&kind).to_owned();
    let _ = call(linked, "ExtHostExtensionService", "$activateByEvent", json!([format!("onDebugAdapterProtocolTracker:{kind}"), 0]), ACTIVATION_TIMEOUT);
    let handle = NEXT_ADAPTER.fetch_add(1, Ordering::Relaxed);
    let session = json!({
        "id": format!("mirai-debug-{}", NEXT_SESSION.fetch_add(1, Ordering::Relaxed)),
        "type": kind,
        "name": config["name"].as_str().unwrap_or(&kind),
        "parent": Value::Null,
        "folderUri": folder_uri,
        "configuration": config,
    });
    ROUTES.lock().unwrap().get_or_insert_with(HashMap::new).insert(handle, on_event);
    if let Err(failure) = call(linked, "ExtHostDebugService", "$startDASession", json!([handle, session]), START_TIMEOUT) {
        if let Some(routes) = ROUTES.lock().unwrap().as_mut() {
            routes.remove(&handle);
        }
        return Err(failure);
    }
    linked.handle.notify_values("ExtHostDebugService", "$acceptDebugSessionStarted", &[session.clone()]);
    linked.handle.notify_values("ExtHostDebugService", "$acceptDebugSessionActiveChanged", &[session.clone()]);
    Ok(Some((ExtensionAdapter { linked: linked.clone(), handle, session }, config)))
}

/// A call to the host that waits for its answer; the error's message when it failed.
fn call(linked: &Linked, proxy: &'static str, method: &'static str, args: Value, timeout: Duration) -> Result<Value, String> {
    let bytes = serde_json::to_vec(&args).map_err(|failure| failure.to_string())?;
    let (_, answer) = linked.handle.call(proxy, method, bytes, timeout);
    match answer.recv() {
        Ok(CallResult::Ok(Reply::Json(value))) => Ok(value),
        Ok(CallResult::Ok(_)) => Ok(Value::Null),
        Ok(CallResult::Err(failure)) => Err(failure.as_ref().and_then(|failure| failure["message"].as_str()).unwrap_or("the extension host refused").to_owned()),
        Err(_) => Err("the extension host stopped".to_owned()),
    }
}

/// debugUtils.ts `convertToVSCPaths(message, false)`: the host sends `source.path`s as uris; Mirai's debugger wants
/// file paths (other schemes as uri text).
pub fn uris_to_paths(message: &mut Value) {
    match message {
        Value::Object(object) => {
            for (key, value) in object.iter_mut() {
                if key == "path" && value.get("scheme").is_some() {
                    *value = Value::String(uri_text(value));
                } else {
                    uris_to_paths(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(uris_to_paths),
        _ => {}
    }
}

fn uri_text(uri: &Value) -> String {
    if let Some(path) = uri_path(uri) {
        return path.to_string_lossy().into_owned();
    }
    let part = |key: &str| uri[key].as_str().unwrap_or_default().to_owned();
    let mut text = format!("{}://{}{}", part("scheme"), part("authority"), part("path"));
    if !part("query").is_empty() {
        text.push('?');
        text.push_str(&part("query"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_uris_become_paths() {
        let mut message = json!({ "type": "response", "command": "stackTrace", "body": { "stackFrames": [
            { "source": { "name": "a.js", "path": { "$mid": 1, "scheme": "file", "authority": "", "path": "/tmp/a.js" } } },
            { "source": { "name": "x", "path": { "scheme": "jdt", "authority": "contents", "path": "/rt.jar/x", "query": "id=1" } } },
            { "source": { "name": "plain", "path": "/already/a/path" } }
        ] } });
        uris_to_paths(&mut message);
        let frames = &message["body"]["stackFrames"];
        assert!(frames[0]["source"]["path"].as_str().unwrap().ends_with("a.js"));
        assert_eq!(frames[1]["source"]["path"], "jdt://contents/rt.jar/x?id=1");
        assert_eq!(frames[2]["source"]["path"], "/already/a/path");
    }

    #[test]
    fn adapter_events_reach_their_session_until_it_exits() {
        let seen: Arc<Mutex<Vec<AdapterEvent>>> = Arc::default();
        let sink = seen.clone();
        ROUTES.lock().unwrap().get_or_insert_with(HashMap::new).insert(9_000, Arc::new(move |event: AdapterEvent| sink.lock().unwrap().push(event)));
        route(9_000, AdapterEvent::Message(json!({ "seq": 1 })));
        route(9_000, AdapterEvent::Exit(Some(0)));
        route(9_000, AdapterEvent::Message(json!({ "seq": 2 })));
        assert_eq!(*seen.lock().unwrap(), vec![AdapterEvent::Message(json!({ "seq": 1 })), AdapterEvent::Exit(Some(0))]);
    }
}
