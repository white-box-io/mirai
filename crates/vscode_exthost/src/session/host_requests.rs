//! Requests from the host that the MainThread actors did not take: console and error lines, activation news, the
//! language feature registrations. Anything else answers `undefined` and is logged once.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{Session, URL_PROTOCOL};
use crate::console::format_console_entry;
use crate::features::registry::FormatterRegistry;
use crate::rpc::{Arg, Reply};

impl Session {
    /// Host console, errors and logger lines go to the session log and stderr.
    pub(super) fn handle_host_request(&mut self, proxy: &str, method: &str, args: &[Arg]) -> Reply {
        let arg = |index: usize| match args.get(index) {
            Some(Arg::Json(value)) => value.clone(),
            _ => Value::Null,
        };
        match (proxy, method) {
            ("MainThreadConsole", "$logExtensionHostMessage") => {
                let message = arg(0);
                let text = format_console_entry(&message);
                self.log.push_console(format!("[{}] {text}", message["severity"].as_str().unwrap_or("log")));
            }
            ("MainThreadErrors", "$onUnexpectedError") => {
                let text = error_text(&arg(0));
                // The host loads @vscode/native-watchdog to die with its parent. Mirai's job object and the host's
                // own 1 s parent-pid check already do that, so a bundle without the native module is expected.
                if text.contains("Cannot find module '@vscode/native-watchdog'") {
                    return Reply::Empty;
                }
                eprintln!("[exthost] unexpected error: {text}");
                self.log.push_console(format!("[unexpected] {text}"));
            }
            ("MainThreadLogger", "$log") => {
                let file = arg(0)["path"].as_str().unwrap_or_default().to_owned();
                for entry in arg(1).as_array().into_iter().flatten() {
                    let line = format!("[{file}] [{}] {}", log_level_name(&entry[0]), entry[1].as_str().unwrap_or_default());
                    self.log.push_console(line);
                }
            }
            ("MainThreadExtensionService", "$getExtension") => {
                let id = arg(0).as_str().unwrap_or_default().to_lowercase();
                return self.extensions.get(&id).map_or(Reply::Empty, |description| Reply::Json(Value::clone(description)));
            }
            // No browser: a URI is already what the host can load.
            ("MainThreadExtensionService", "$asBrowserUri") => return Reply::Json(arg(0)),
            ("MainThreadExtensionService", "$onWillActivateExtension") => {
                self.log.activation_started.insert(arg(0)["value"].as_str().unwrap_or_default().to_lowercase());
            }
            ("MainThreadExtensionService", "$onDidActivateExtension") => {
                self.log.push_activated(arg(0)["value"].as_str().unwrap_or_default().to_owned());
            }
            ("MainThreadExtensionService", "$onExtensionRuntimeError") => {
                let line = format!("[{}] {}", arg(0)["value"].as_str().unwrap_or_default(), error_text(&arg(1)));
                eprintln!("[exthost] {line}");
                self.log.push_console(line);
            }
            ("MainThreadExtensionService", "$onExtensionActivationError") => {
                let id = arg(0)["value"].as_str().unwrap_or_default().to_owned();
                let message = arg(1)["message"].as_str().map(str::to_owned).unwrap_or_else(|| arg(1).to_string());
                eprintln!("[exthost] activating {id} failed: {message}");
                self.log.activation_errors.insert(id, message);
            }
            ("MainThreadWindow", "$getInitialState") => return Reply::Json(json!({ "isFocused": true, "isActive": true })),
            ("MainThreadUrls", "$createAppUri") => return Reply::Json(app_uri(&arg(0))),
            // No sign-in and no AI through extensions: these APIs stay callable and report nothing.
            ("MainThreadLanguageModelTools", "$getTools")
            | ("MainThreadAuthentication", "$getAccounts")
            | ("MainThreadLanguageModels", "$selectChatModels")
            | ("MainThreadChatAgents2", "$provideCustomAgents" | "$provideInstructions" | "$provideSkills" | "$provideSlashCommands" | "$provideHooks" | "$providePlugins") => {
                return Reply::Json(json!([]));
            }
            ("MainThreadLanguageFeatures", method) if FormatterRegistry::handles(method) => {
                self.registry.lock().unwrap().apply_host_call(method, args);
            }
            _ => self.note_unsupported(proxy, method),
        }
        // Every other MainThread* method answers `undefined` until a later phase gives it a real answer.
        Reply::Empty
    }

    fn note_unsupported(&mut self, proxy: &str, method: &str) {
        if let Some(line) = first_unsupported(&mut self.unsupported, &format!("{proxy}.{method}")) {
            eprintln!("[exthost] {line}");
            self.log.push_console(line);
        }
    }
}

/// The line to log the first time `name` is seen; nothing after that.
fn first_unsupported(seen: &mut HashSet<String>, name: &str) -> Option<String> {
    seen.insert(name.to_owned()).then(|| format!("not supported yet: {name}"))
}

/// urlService.ts `NativeURLService.create`: the uri with Mirai's scheme.
pub fn app_uri(uri: &Value) -> Value {
    let text = |key: &str| uri[key].as_str().unwrap_or_default().to_owned();
    let (authority, mut path) = (text("authority"), text("path"));
    if !authority.is_empty() && !path.is_empty() && !path.starts_with('/') {
        path.insert(0, '/');
    }
    json!({ "$mid": 1, "scheme": URL_PROTOCOL, "authority": authority, "path": path, "query": text("query"), "fragment": text("fragment") })
}

/// A `SerializedError` (or any thrown value) as one string: its stack, else its message.
fn error_text(error: &Value) -> String {
    error["stack"].as_str().or(error["message"].as_str()).map_or_else(|| error.to_string(), str::to_owned)
}

/// `LogLevel` of platform/log/common/log.ts.
pub fn log_level_name(level: &Value) -> &'static str {
    match level.as_u64() {
        Some(0) => "off",
        Some(1) => "trace",
        Some(2) => "debug",
        Some(3) => "info",
        Some(4) => "warning",
        _ => "error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unsupported_call_is_logged_once() {
        let mut seen = HashSet::new();
        assert_eq!(first_unsupported(&mut seen, "MainThreadFoo.$bar").as_deref(), Some("not supported yet: MainThreadFoo.$bar"));
        assert_eq!(first_unsupported(&mut seen, "MainThreadFoo.$bar"), None);
        assert!(first_unsupported(&mut seen, "MainThreadFoo.$baz").is_some());
    }

    #[test]
    fn app_uris_take_mirai_scheme() {
        let uri = app_uri(&json!({ "scheme": "https", "authority": "pub.ext", "path": "cb", "query": "a=1", "fragment": "" }));
        assert_eq!(uri["scheme"], "mirai");
        assert_eq!(uri["path"], "/cb");
    }
}
