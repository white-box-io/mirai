//! Editors, documents, links and terminals extensions ask for: `showTextDocument` opens the file in Mirai's
//! editor, `openTextDocument` gives the host the file's text, `env.openExternal` opens the browser, and
//! `createTerminal` opens a terminal tab.

use std::time::Duration;

use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::docs::uri::DocUri;
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::rpc::Reply;
use vscode_exthost::session::CallResult;

use crate::commands::file_path;
use crate::{ExtHost, ExtHostEvent};

impl ExtHost {
    pub(crate) fn handle_editor_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let answer = match (request.proxy, request.method.as_str()) {
            ("MainThreadTextEditors", "$tryShowTextDocument") => {
                let options = request.json(1);
                let line = options["selection"]["startLineNumber"].as_u64().map(|line| line as u32);
                if let Some(path) = file_path(&request.json(0)) {
                    cx.emit(ExtHostEvent::OpenFile { path, line, preserve_focus: options["preserveFocus"] == true });
                }
                Value::Null
            }
            ("MainThreadTextEditors", "$tryApplyEdits" | "$tryInsertSnippet") => json!(false),
            ("MainThreadDocuments", "$tryOpenDocument") => return self.open_document(request, cx),
            // Nothing here can write an editor's text to disk, so the extension is told it was not saved.
            ("MainThreadDocuments", "$trySaveDocument") => json!(false),
            ("MainThreadWindow", "$openUri") => {
                let text = request.str(1);
                let link = if text.is_empty() { request.json(0)["path"].as_str().unwrap_or_default().to_owned() } else { text };
                if link.starts_with("http://") || link.starts_with("https://") || link.starts_with("mailto:") {
                    cx.open_url(&link);
                } else {
                    self.open_uri(&request.json(0), false, cx);
                }
                json!(true)
            }
            ("MainThreadTerminalService", "$createTerminal") => {
                let config = request.json(1);
                let strings = |value: &Value| value.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
                let env = config["env"].as_object().map(|env| env.iter().filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned()))).collect()).unwrap_or_default();
                let cwd = file_path(&config["cwd"]).or_else(|| config["cwd"].as_str().map(std::path::PathBuf::from));
                cx.emit(ExtHostEvent::CreateTerminal {
                    id: terminal_id(&request.json(0)),
                    name: config["name"].as_str().unwrap_or("Extension").to_owned(),
                    cwd,
                    shell: config["shellPath"].as_str().map(str::to_owned),
                    args: strings(&config["shellArgs"]),
                    env,
                });
                Value::Null
            }
            ("MainThreadTerminalService", "$sendText") => {
                cx.emit(ExtHostEvent::TerminalSendText { id: terminal_id(&request.json(0)), text: request.str(1), execute: request.json(2) != false });
                Value::Null
            }
            // `environmentVariableCollection`: what the extension adds to every new terminal. The Claude Code
            // extension puts CLAUDE_CODE_SSE_PORT there, so `claude` in a Mirai terminal opens files in Mirai.
            ("MainThreadTerminalService", "$setEnvironmentVariableCollection") => {
                terminal::set_extension_env(&request.str(0), env_rules(&request.json(2)));
                Value::Null
            }
            ("MainThreadTerminalService", "$show") => {
                cx.emit(ExtHostEvent::TerminalShow(terminal_id(&request.json(0))));
                Value::Null
            }
            ("MainThreadTerminalService", "$dispose") => {
                cx.emit(ExtHostEvent::TerminalDispose(terminal_id(&request.json(0))));
                Value::Null
            }
            _ => Value::Null,
        };
        self.reply(request.req, answer);
    }

    /// Whether the extension a `mirai://<publisher.name>/…` link is for registered `registerUriHandler` in this host.
    pub fn takes_link(&self, link: &str) -> bool {
        let Some(uri) = vscode_exthost::session::parse_app_uri(link) else { return false };
        let extension = uri["authority"].as_str().unwrap_or_default().to_lowercase();
        self.link().is_some_and(|linked| linked.shared.lock().unwrap().uri_handlers.contains(&extension))
    }

    /// Hands a `mirai://` link (an extension's sign-in coming back from the browser) to the running host, which
    /// passes it to the extension. False when the host is not running.
    pub fn hand_app_link(&self, link: &str) -> bool {
        match self.link() {
            Some(linked) if linked.is_running() => {
                linked.handle.open_uri(link);
                true
            }
            _ => false,
        }
    }

    /// `$tryOpenDocument(uri)`: the host gets the document's text (a file from disk, else from the extension's
    /// content provider), then the answer.
    fn open_document(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let uri = request.json(0);
        let req = request.req;
        let Some(linked) = self.link() else { return self.reply_error(req, "extensions are not running") };
        let scheme = uri["scheme"].as_str().unwrap_or_default().to_owned();
        let provider = linked.shared.lock().unwrap().content_provider_for(&scheme);
        let doc = DocUri { scheme: scheme.clone(), authority: uri["authority"].as_str().unwrap_or_default().to_owned(), path: uri["path"].as_str().unwrap_or_default().to_owned() };
        let path = file_path(&uri);
        let answer_uri = uri.clone();
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move {
                    if linked.docs.version_id(&doc.key()).is_some() {
                        return true;
                    }
                    let text = match (path, provider) {
                        (Some(path), _) => std::fs::read_to_string(path).ok(),
                        (None, Some(provider)) => provided_text(&linked, provider, &uri),
                        (None, None) => None,
                    };
                    let Some(text) = text else { return false };
                    let language = language_for(&doc.path);
                    linked.docs.open(doc, &language, &text, 1, false);
                    true
                })
                .await;
            this.update(cx, |this, _| {
                if opened {
                    this.reply(req, answer_uri);
                } else {
                    this.reply_error(req, "cannot open the document");
                }
            })
            .ok();
        })
        .detach();
    }
}

fn provided_text(linked: &vscode_exthost::app_host::Linked, provider: u32, uri: &Value) -> Option<String> {
    let args = serde_json::to_vec(&json!([provider, uri])).ok()?;
    let (_, answer) = linked.handle.call("ExtHostDocumentContentProviders", "$provideTextDocumentContent", args, Duration::from_secs(15));
    match answer.recv().ok()? {
        CallResult::Ok(Reply::Json(Value::String(text))) => Some(text),
        _ => None,
    }
}

/// The host's serialised collection: `[[variable, { value, type }], ...]`, type 1 replace, 2 append, 3 prepend.
fn env_rules(collection: &Value) -> Vec<terminal::EnvRule> {
    collection
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let variable = entry.get(0)?.as_str()?.to_owned();
            let mutator = entry.get(1)?;
            let value = mutator["value"].as_str()?.to_owned();
            let change = match mutator["type"].as_u64() {
                Some(2) => terminal::EnvChange::Append,
                Some(3) => terminal::EnvChange::Prepend,
                _ => terminal::EnvChange::Replace,
            };
            Some(terminal::EnvRule { variable, value, change })
        })
        .collect()
}

/// A terminal's id as the host sends it: its own string id, or a number once the window gave it one.
fn terminal_id(value: &Value) -> String {
    match value {
        Value::String(id) => id.clone(),
        other => other.to_string(),
    }
}

/// A language id from the file name, for documents the editor did not open itself.
fn language_for(path: &str) -> String {
    let extension = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    match extension.as_str() {
        "js" | "cjs" | "mjs" => "javascript",
        "ts" | "cts" | "mts" => "typescript",
        "jsx" => "javascriptreact",
        "tsx" => "typescriptreact",
        "json" => "json",
        "md" => "markdown",
        "php" => "php",
        "py" => "python",
        "rs" => "rust",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" => "scss",
        "yml" | "yaml" => "yaml",
        "sh" => "shellscript",
        _ => "plaintext",
    }
    .to_owned()
}
