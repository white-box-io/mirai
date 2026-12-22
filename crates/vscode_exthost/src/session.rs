//! Main-thread side of one extension host session: init data, the startup calls the workbench's MainThread* actors
//! make, and a dispatcher for requests from the host. Cut down from rscode's session.rs: no settings files, storage,
//! secrets, file system or search yet; every MainThread* request it does not know answers `undefined`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Map, Value, json};

use crate::console::format_console_entry;
use crate::features::registry::SharedRegistry;
use crate::main_thread::{Handled, MainThread};
use crate::rpc::{self, Arg, Message, Reply};
use crate::scan::{ScannedExtension, extension_identifier, file_uri};
use crate::utc::logs_folder_name;
use crate::{ExtensionHost, Incoming, proxy_id, proxy_name};

/// product.json `urlProtocol`: `mirai://` links.
pub const URL_PROTOCOL: &str = "mirai";

/// workspace.ts `WorkbenchMode.Editor`.
pub const WORKBENCH_MODE_EDITOR: u8 = 1;

pub struct SessionPaths<'a> {
    /// The folder that holds out-exthost (the host bundle).
    pub app_root: &'a Path,
    /// Mirai's folder for extension state and logs.
    pub user_data: &'a Path,
    /// The project's folders; empty for a window with no project.
    pub folders: &'a [PathBuf],
}

/// <userData>/logs/<session start>/window1, one session start per Mirai process.
pub fn window_logs_path(user_data: &Path) -> PathBuf {
    static SESSION_START: OnceLock<String> = OnceLock::new();
    user_data.join("logs").join(SESSION_START.get_or_init(|| logs_folder_name(SystemTime::now()))).join("window1")
}

/// `IExtensionHostInitData` for a desktop window.
pub fn init_data(paths: &SessionPaths, extensions: &[ScannedExtension], version: &str) -> Value {
    let descriptions: Vec<&Value> = extensions.iter().map(|e| &*e.description).collect();
    let ids: Vec<Value> = extensions.iter().map(|e| extension_identifier(&e.id)).collect();
    // ImplicitActivationEvents.createActivationEventsMap: lowercase ids, extensions without events left out.
    let mut activation_events = Map::new();
    for extension in extensions {
        let events = crate::activation_events::read_activation_events(&extension.id, &extension.description);
        if !events.is_empty() {
            activation_events.insert(extension.id.to_lowercase(), json!(events));
        }
    }
    json!({
        "version": version,
        "quality": null,
        "parentPid": std::process::id(),
        "environment": {
            "isExtensionDevelopmentDebug": false,
            "appName": crate::PRODUCT_NAME,
            "appHost": "desktop",
            "appRoot": file_uri(paths.app_root),
            "appLanguage": "en",
            "isExtensionTelemetryLoggingOnly": false,
            "appUriScheme": URL_PROTOCOL,
            "globalStorageHome": file_uri(&paths.user_data.join("User/globalStorage")),
            "workspaceStorageHome": file_uri(&paths.user_data.join("User/workspaceStorage")),
            "extensionLogLevel": [],
        },
        "workspace": workspace_identity(paths.folders),
        "extensions": {
            "versionId": 1,
            "allExtensions": descriptions,
            "activationEvents": activation_events,
            "myExtensions": ids,
        },
        "telemetryInfo": { "sessionId": "", "machineId": "", "sqmId": "", "devDeviceId": "", "firstSessionDate": "" },
        "logLevel": 3,
        "loggers": [],
        "logsLocation": file_uri(&window_logs_path(paths.user_data).join("exthost")),
        // The local host starts EagerManualStart: the main side sends $startExtensionHost.
        "autoStart": false,
        "remote": { "isRemote": false, "authority": null, "connectionData": null },
        "consoleForward": { "includeStack": false, "logNative": false },
        "uiKind": 1,
    })
}

/// `IStaticWorkspaceData` without folders, or null for a window with no project.
pub fn workspace_identity(folders: &[PathBuf]) -> Value {
    let Some(first) = folders.first() else { return Value::Null };
    let name = first.file_name().map_or_else(|| first.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned());
    json!({ "id": workspace_id(folders), "name": name, "transient": false, "configuration": null, "isUntitled": false })
}

/// `IWorkspaceData`: the identity and each folder's `uri`, `name` and `index`.
pub fn workspace_data(folders: &[PathBuf]) -> Value {
    let mut data = workspace_identity(folders);
    if data.is_null() {
        return data;
    }
    let list: Vec<Value> = folders
        .iter()
        .enumerate()
        .map(|(index, folder)| json!({ "uri": file_uri(folder), "name": folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), "index": index }))
        .collect();
    data["folders"] = json!(list);
    data
}

/// `getSingleFolderWorkspaceIdentifier`: MD5 of the path and the folder's birth time in milliseconds, so a folder
/// created again gets new workspace storage. Several folders: MD5 of their paths, one per line.
pub fn workspace_id(folders: &[PathBuf]) -> String {
    use md5::Digest;
    let digest = match folders {
        [folder] => {
            let birth_time = std::fs::metadata(folder).and_then(|metadata| metadata.created()).ok();
            let millis = birth_time.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map(|age| age.as_millis().to_string());
            md5::Md5::new().chain_update(folder.to_string_lossy().as_bytes()).chain_update(millis.unwrap_or_default()).finalize()
        }
        folders => {
            let joined: Vec<String> = folders.iter().map(|folder| folder.to_string_lossy().to_lowercase()).collect();
            md5::Md5::new().chain_update(joined.join("\n").as_bytes()).finalize()
        }
    };
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Debug)]
pub enum CallResult {
    Ok(Reply),
    Err(Option<Value>),
}

/// What the main thread saw from the host during a session.
#[derive(Default, Debug)]
pub struct SessionLog {
    /// "Proxy.$method" -> number of requests from the host.
    pub host_calls: BTreeMap<String, u32>,
    /// Extension id -> activation error message.
    pub activation_errors: BTreeMap<String, String>,
    pub activated: Vec<String>,
    /// Lowercase ids of extensions whose activation started (`$onWillActivateExtension`).
    pub activation_started: HashSet<String>,
    /// The last console lines of the host, newest last, at most `CONSOLE_LINES`.
    pub console: Vec<String>,
}

const CONSOLE_LINES: usize = 200;
const ACTIVATED_EXTENSIONS: usize = 200;
const MAX_ORPHAN_REPLIES: usize = 1024;

impl SessionLog {
    fn push_console(&mut self, line: String) {
        if self.console.len() == CONSOLE_LINES {
            self.console.remove(0);
        }
        self.console.push(line);
    }

    fn push_activated(&mut self, id: String) {
        if self.activated.len() == ACTIVATED_EXTENSIONS {
            self.activated.remove(0);
        }
        self.activated.push(id);
    }
}

pub struct Session {
    pub host: ExtensionHost,
    pub(crate) next_req: u32,
    pub(crate) results: HashMap<u32, CallResult>,
    /// Requests whose reply nobody takes: dropped when it arrives.
    pub(crate) unawaited: HashSet<u32>,
    /// The formatters extensions register; shared with the supervisor's owner.
    pub registry: SharedRegistry,
    pub log: SessionLog,
    /// `IExtensionDescription`s by lowercase id, for `$getExtension`.
    extensions: HashMap<String, Arc<Value>>,
    /// `isWorkspaceTrusted` for `$initializeWorkspace`.
    pub workspace_trusted: bool,
    /// Prints every message both ways to stderr (MIRAI_EXTHOST_TRACE).
    pub(crate) trace: bool,
    /// Storage, secrets, settings, commands and the UI sink.
    pub main: MainThread,
    /// The extensions of this session, for settings changes.
    pub(crate) scanned: Vec<ScannedExtension>,
    /// Our request to the host -> the host request waiting on its answer (`executeCommand` of an extension command).
    pub(crate) relays: HashMap<u32, u32>,
}

impl Session {
    pub fn new(host: ExtensionHost) -> Self {
        Session {
            host,
            next_req: 0,
            results: HashMap::new(),
            unawaited: HashSet::new(),
            registry: SharedRegistry::default(),
            log: SessionLog::default(),
            extensions: HashMap::new(),
            workspace_trusted: true,
            trace: std::env::var_os("MIRAI_EXTHOST_TRACE").is_some(),
            main: MainThread::detached(),
            scanned: Vec::new(),
            relays: HashMap::new(),
        }
    }

    /// Sends `proxy.method` with JSON arguments (VSBuffers as `{"$vsbuffer": base64}`); answers the request number.
    pub fn send_values(&mut self, proxy: &str, method: &str, args: Vec<Value>) -> u32 {
        self.send(proxy, method, args.into_iter().map(Arg::from_value).collect(), false)
    }

    /// Answers a host request the UI (or a relay) took on: `Ok` with the value, `Err` with a serialized error.
    pub fn reply_later(&mut self, req: u32, result: Result<Reply, Value>) {
        let message = match result {
            Ok(value) => Message::ReplyOk { req, value },
            Err(error) => Message::ReplyErr { req, error: Some(error) },
        };
        self.host.send(rpc::encode(&message));
    }

    /// The calls the workbench makes once the handshake is done (MainThreadConfiguration, MainThreadWorkspace,
    /// MainThreadTelemetry constructors, then the extension service).
    pub fn start(&mut self, extensions: &[ScannedExtension], configuration: Value, workspace: Value, timeout: Duration) -> anyhow::Result<()> {
        self.extensions = extensions.iter().map(|e| (e.id.to_lowercase(), e.description.clone())).collect();
        self.scanned = extensions.to_vec();
        self.notify("ExtHostConfiguration", "$initializeConfiguration", vec![configuration]);
        self.notify("ExtHostWorkspace", "$initializeWorkspace", vec![workspace, json!(WORKBENCH_MODE_EDITOR), json!(self.workspace_trusted)]);
        // TelemetryLevel.NONE and supportsTelemetry = false: Mirai sends no telemetry.
        self.notify("ExtHostTelemetry", "$initializeTelemetryLevel", vec![json!(0), json!(false), json!({ "usage": false, "error": false })]);
        // MainThreadEditorTabs sends the model on construction; an empty window has one active group with no tabs.
        self.notify("ExtHostEditorTabs", "$acceptEditorTabModel", vec![json!([{ "isActive": true, "viewColumn": 0, "groupId": 0, "tabs": [] }])]);
        let delta = json!({ "versionId": 1, "toRemove": [], "toAdd": [], "addActivationEvents": {}, "myToRemove": [], "myToAdd": [] });
        match self.request("ExtHostExtensionService", "$startExtensionHost", vec![Arg::Json(delta)], Some(timeout))? {
            CallResult::Ok(_) => Ok(()),
            CallResult::Err(error) => anyhow::bail!("ExtHostExtensionService.$startExtensionHost failed: {}", error.unwrap_or(Value::Null)),
        }
    }

    /// `ExtHostExtensionService.$activateByEvent(event, ActivationKind.Normal)`; activates every extension
    /// listening to `event` (`onLanguage:php`, `*`, `onStartupFinished`).
    pub fn activate_by_event(&mut self, event: &str, timeout: Duration) -> anyhow::Result<()> {
        match self.request("ExtHostExtensionService", "$activateByEvent", vec![Arg::Json(json!(event)), Arg::Json(json!(0))], Some(timeout))? {
            CallResult::Ok(_) => Ok(()),
            CallResult::Err(error) => anyhow::bail!("activating {event} failed: {}", error.unwrap_or(Value::Null)),
        }
    }

    /// Sends a request and drops its reply.
    pub fn notify(&mut self, proxy: &str, method: &str, args: Vec<Value>) {
        let req = self.send(proxy, method, args.into_iter().map(Arg::from_value).collect(), false);
        if self.results.remove(&req).is_none() {
            self.mark_unawaited(req);
        }
    }

    fn send(&mut self, proxy: &str, method: &str, args: Vec<Arg>, cancellable: bool) -> u32 {
        if self.trace {
            eprintln!("main> {proxy}.{method} {args:?}");
        }
        self.next_req += 1;
        let req = self.next_req;
        let message = Message::Request { req, rpc_id: proxy_id(proxy), method: method.into(), args, cancellable };
        self.host.send(rpc::encode(&message));
        req
    }

    /// Sends a request and serves host requests until its reply arrives; `None` waits as long as the host is alive.
    pub fn request(&mut self, proxy: &str, method: &str, args: Vec<Arg>, timeout: Option<Duration>) -> anyhow::Result<CallResult> {
        let req = self.send(proxy, method, args, false);
        let deadline = timeout.map(|timeout| Instant::now() + timeout);
        loop {
            if let Some(result) = self.results.remove(&req) {
                return Ok(result);
            }
            let left = match deadline {
                Some(deadline) => match deadline.checked_duration_since(Instant::now()) {
                    Some(left) => left,
                    None => {
                        self.mark_unawaited(req);
                        return Err(anyhow::anyhow!("{proxy}.{method} timed out"));
                    }
                },
                None => Duration::from_secs(60),
            };
            match self.pump(left) {
                Ok(true) => {}
                Ok(false) => {
                    self.mark_unawaited(req);
                    anyhow::bail!("extension host exited during {proxy}.{method}");
                }
                Err(error) => {
                    self.mark_unawaited(req);
                    return Err(error);
                }
            }
        }
    }

    fn mark_unawaited(&mut self, req: u32) {
        self.unawaited.insert(req);
        while self.unawaited.len() > MAX_ORPHAN_REPLIES {
            let Some(oldest) = self.unawaited.iter().min().copied() else { break };
            self.unawaited.remove(&oldest);
        }
    }

    fn keep_reply(&mut self, req: u32, result: CallResult) {
        while self.results.len() >= MAX_ORPHAN_REPLIES {
            let Some(oldest) = self.results.keys().min().copied() else { break };
            self.results.remove(&oldest);
        }
        self.results.insert(req, result);
    }

    /// Handles one incoming message, waiting up to `timeout`. Returns false once the host is gone.
    pub fn pump(&mut self, timeout: Duration) -> anyhow::Result<bool> {
        let Some(incoming) = self.host.recv_timeout(timeout) else { return Ok(true) };
        let bytes = match incoming {
            Incoming::Message(bytes) => bytes,
            Incoming::Closed => return Ok(false),
            Incoming::Wake => return Ok(true),
        };
        match rpc::decode(&bytes)? {
            Message::Request { req, rpc_id, method, args, .. } => {
                self.host.send(rpc::encode(&Message::Acknowledged { req }));
                let proxy = proxy_name(rpc_id);
                if self.trace {
                    eprintln!("host> {proxy}.{method} {args:?}");
                }
                *self.log.host_calls.entry(format!("{proxy}.{method}")).or_default() += 1;
                let handled = match self.handle_main_thread(req, proxy, &method, &args) {
                    Some(handled) => handled,
                    None => Handled::Reply(self.handle_host_request(proxy, &method, &args)),
                };
                match handled {
                    Handled::Reply(value) => self.host.send(rpc::encode(&Message::ReplyOk { req, value })),
                    Handled::Error(error) => self.host.send(rpc::encode(&Message::ReplyErr { req, error: Some(error) })),
                    Handled::Later => {}
                }
            }
            Message::ReplyOk { req, value } => {
                if let Some(waiting) = self.relays.remove(&req) {
                    self.reply_later(waiting, Ok(value));
                } else if !self.unawaited.remove(&req) {
                    self.keep_reply(req, CallResult::Ok(value));
                }
            }
            Message::ReplyErr { req, error } => {
                if let Some(waiting) = self.relays.remove(&req) {
                    self.host.send(rpc::encode(&Message::ReplyErr { req: waiting, error }));
                } else if !self.unawaited.remove(&req) {
                    self.keep_reply(req, CallResult::Err(error));
                }
            }
            Message::Cancel { .. } | Message::Acknowledged { .. } => {}
        }
        Ok(true)
    }

    /// Serves host messages until `duration` has passed or the host is gone; false when it is gone.
    pub fn pump_for(&mut self, duration: Duration) -> anyhow::Result<bool> {
        let deadline = Instant::now() + duration;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            if !self.pump(left)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Host console, errors and logger lines go to the session log and stderr.
    fn handle_host_request(&mut self, proxy: &str, method: &str, args: &[Arg]) -> Reply {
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
            ("MainThreadLanguageFeatures", "$registerDocumentFormattingSupport" | "$registerRangeFormattingSupport" | "$registerCompletionsProvider" | "$registerHoverProvider" | "$registerDefinitionSupport" | "$registerReferenceSupport" | "$registerRenameSupport" | "$unregister") => {
                self.registry.lock().unwrap().apply_host_call(method, args);
            }
            _ => {}
        }
        // Every other MainThread* method answers `undefined` until a later phase gives it a real answer.
        Reply::Empty
    }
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
    fn a_window_without_a_project_has_no_workspace() {
        assert_eq!(workspace_identity(&[]), Value::Null);
        assert_eq!(workspace_data(&[]), Value::Null);
    }

    #[test]
    fn workspace_data_lists_every_folder() {
        let folders = [PathBuf::from("first"), PathBuf::from("second")];
        let data = workspace_data(&folders);
        assert_eq!(data["name"], "first");
        assert_eq!(data["folders"][1]["name"], "second");
        assert_eq!(data["folders"][1]["index"], 1);
        assert_eq!(data["id"].as_str().unwrap().len(), 32);
    }

    #[test]
    fn several_folders_have_a_stable_id() {
        let folders = [PathBuf::from("A"), PathBuf::from("b")];
        assert_eq!(workspace_id(&folders), workspace_id(&[PathBuf::from("a"), PathBuf::from("B")]));
    }

    #[test]
    fn app_uris_take_mirai_scheme() {
        let uri = app_uri(&json!({ "scheme": "https", "authority": "pub.ext", "path": "cb", "query": "a=1", "fragment": "" }));
        assert_eq!(uri["scheme"], "mirai");
        assert_eq!(uri["path"], "/cb");
    }

    #[test]
    fn init_data_names_mirai() {
        let folders = [std::env::temp_dir()];
        let paths = SessionPaths { app_root: Path::new("app"), user_data: Path::new("data"), folders: &folders };
        let data = init_data(&paths, &[], "1.27.0");
        assert_eq!(data["environment"]["appName"], "Mirai");
        assert_eq!(data["autoStart"], false);
        assert!(data["workspace"]["id"].is_string());
    }
}
