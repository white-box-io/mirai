//! Routes one host request: storage, secrets, settings and commands answered here; window work to the UI sink.

use serde_json::{Value, json};

use super::ui::{UiRequest, goes_to_ui};
use super::{Handled, error};
use crate::rpc::{Arg, Reply};
use crate::session::Session;

fn json_arg(args: &[Arg], index: usize) -> Value {
    match args.get(index) {
        Some(Arg::Json(value)) => value.clone(),
        Some(Arg::JsonWithBuffers { json, .. }) => json.clone(),
        _ => Value::Null,
    }
}

fn str_arg(args: &[Arg], index: usize) -> String {
    json_arg(args, index).as_str().unwrap_or_default().to_owned()
}

impl Session {
    /// The answer for `proxy.method`, or `None` when the old dispatcher in session.rs handles it.
    pub(crate) fn handle_main_thread(&mut self, req: u32, proxy: &'static str, method: &str, args: &[Arg]) -> Option<Handled> {
        let empty = Some(Handled::Reply(Reply::Empty));
        match (proxy, method) {
            ("MainThreadStorage", "$initializeExtensionStorage") => {
                let shared = json_arg(args, 0).as_bool().unwrap_or(true);
                let value = self.main.storage.initial_value(shared, &str_arg(args, 1));
                Some(Handled::Reply(value.map_or(Reply::Empty, |text| Reply::Json(Value::String(text)))))
            }
            ("MainThreadStorage", "$setValue") => {
                let shared = json_arg(args, 0).as_bool().unwrap_or(true);
                self.main.storage.set_value(shared, &str_arg(args, 1), json_arg(args, 2));
                empty
            }
            ("MainThreadStorage", _) => empty,
            ("MainThreadSecretState", "$getPassword") => {
                let value = self.main.secrets.get(&str_arg(args, 0), &str_arg(args, 1));
                Some(Handled::Reply(value.map_or(Reply::Empty, |text| Reply::Json(Value::String(text)))))
            }
            ("MainThreadSecretState", "$setPassword") => {
                self.main.secrets.set(&str_arg(args, 0), &str_arg(args, 1), &str_arg(args, 2));
                empty
            }
            ("MainThreadSecretState", "$deletePassword") => {
                self.main.secrets.delete(&str_arg(args, 0), &str_arg(args, 1));
                empty
            }
            ("MainThreadSecretState", "$getKeys") => Some(Handled::Reply(Reply::Json(json!(self.main.secrets.keys(&str_arg(args, 0)))))),
            ("MainThreadConfiguration", "$updateConfigurationOption" | "$removeConfigurationOption") => {
                let key = str_arg(args, 1);
                let value = (method == "$updateConfigurationOption").then(|| json_arg(args, 2)).filter(|value| !value.is_null());
                let change = self.main.settings.update(&key, value, &self.scanned);
                let keys = crate::config::context_keys(&self.scanned, self.main.settings.values());
                self.main.shared.lock().unwrap().set_config(keys);
                self.notify("ExtHostConfiguration", "$acceptConfigurationChanged", change);
                empty
            }
            ("MainThreadCommands", "$registerCommand") => {
                self.main.shared.lock().unwrap().register_command(&str_arg(args, 0));
                empty
            }
            ("MainThreadCommands", "$unregisterCommand") => {
                self.main.shared.lock().unwrap().unregister_command(&str_arg(args, 0));
                empty
            }
            ("MainThreadCommands", "$fireCommandActivationEvent" | "$registerCommandForwarding") => empty,
            ("MainThreadCommands", "$getCommands") => {
                let mut commands: Vec<String> = self.main.shared.lock().unwrap().commands.iter().cloned().collect();
                commands.extend(super::commands::BUILT_IN_COMMANDS.iter().map(|id| id.to_string()));
                Some(Handled::Reply(Reply::Json(json!(commands))))
            }
            ("MainThreadCommands", "$executeCommand") => Some(self.execute_command(req, &str_arg(args, 0), command_args(args.get(1)))),
            ("MainThreadDocumentContentProviders", "$registerTextContentProvider") => {
                let handle = json_arg(args, 0).as_u64().unwrap_or_default() as u32;
                let mut shared = self.main.shared.lock().unwrap();
                shared.content_providers.insert(handle, str_arg(args, 1));
                shared.version += 1;
                empty
            }
            ("MainThreadDocumentContentProviders", "$unregisterTextContentProvider") => {
                let handle = json_arg(args, 0).as_u64().unwrap_or_default() as u32;
                self.main.shared.lock().unwrap().content_providers.remove(&handle);
                empty
            }
            ("MainThreadWorkspace", "$requestWorkspaceTrust") => Some(Handled::Reply(Reply::Json(json!(true)))),
            ("MainThreadWorkspace", "$checkExists") => {
                let folders: Vec<std::path::PathBuf> = json_arg(args, 0).as_array().into_iter().flatten().filter_map(super::workspace_edit::uri_path).collect();
                let includes: Vec<String> = json_arg(args, 1).as_array().into_iter().flatten().filter_map(|value| value.as_str().map(str::to_owned)).collect();
                Some(Handled::Reply(Reply::Json(json!(super::file_search::any_file_matches(&folders, &includes)))))
            }
            ("MainThreadDiagnostics", "$changeMany" | "$clear") => {
                let values: Vec<Value> = (0..args.len()).map(|index| json_arg(args, index)).collect();
                crate::features::diagnostics::apply(method, &values);
                empty
            }
            ("MainThreadDiagnostics", _) => empty,
            _ if super::services::handles(proxy) => self.handle_service(req, proxy, method, args),
            _ if goes_to_ui(proxy, method) => Some(self.forward_to_ui(req, proxy, method, args)),
            _ => None,
        }
    }

    /// `executeCommand` from an extension: `setContext` here, an extension's own command back in the host, every
    /// other command (`vscode.open`, `vscode.diff`, workbench commands) in the window.
    fn execute_command(&mut self, req: u32, id: &str, args: Vec<Value>) -> Handled {
        if id == "setContext" {
            let key = args.first().and_then(Value::as_str).unwrap_or_default().to_owned();
            self.main.shared.lock().unwrap().set_context(&key, args.get(1).cloned().unwrap_or(Value::Null));
            return Handled::Reply(Reply::Empty);
        }
        if self.main.shared.lock().unwrap().commands.contains(id) {
            let mut call = vec![Value::String(id.to_owned())];
            call.extend(args);
            let ours = self.send_values("ExtHostCommands", "$executeContributedCommand", call);
            self.relays.insert(ours, req);
            return Handled::Later;
        }
        let forwarded = vec![Arg::Json(Value::String(id.to_owned())), Arg::Json(Value::Array(args))];
        self.forward_to_ui(req, "MainThreadCommands", "$executeCommand", &forwarded)
    }

    pub(crate) fn forward_to_ui(&mut self, req: u32, proxy: &'static str, method: &str, args: &[Arg]) -> Handled {
        let Some(sink) = self.main.ui.clone() else {
            // No window (the probe): every UI call answers `undefined`.
            return Handled::Reply(Reply::Empty);
        };
        sink(UiRequest { req: Some(req), proxy, method: method.to_owned(), args: args.to_vec() });
        Handled::Later
    }

    /// A command the window ran for the host failed or is unknown.
    pub fn command_not_found(id: &str) -> Value {
        error("Error", &format!("command '{id}' not found"))
    }
}

/// `$executeCommand`'s arguments: a plain array, or one wrapped as `SerializableObjectWithBuffers`.
fn command_args(arg: Option<&Arg>) -> Vec<Value> {
    let value = match arg {
        Some(Arg::Json(value)) => value.clone(),
        Some(Arg::JsonWithBuffers { json, .. }) => json.clone(),
        _ => Value::Null,
    };
    match value {
        Value::Array(items) => items,
        Value::Null => Vec::new(),
        other => vec![other],
    }
}
