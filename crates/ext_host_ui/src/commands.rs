//! Running commands: an extension's own commands go back to the host; the built-in ones extensions call
//! (`vscode.open`, `vscode.diff`, view focus commands) are answered by the window.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::channel::oneshot;

use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::session::CallResult;

use crate::messages::Notice;
use crate::{ContributedCommand, ExtHost, ExtHostEvent, when};

/// A command may wait for the user (a quick pick, a sign in), so it gets a long time.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// Far above the ids messages.rs hands out, as all notices share one stack.
static NEXT_COMMAND_NOTICE: AtomicU64 = AtomicU64::new(1 << 48);

impl ExtHost {
    /// `MainThreadCommands.$executeCommand` for a command no extension registered.
    pub(crate) fn handle_command_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let id = request.str(0);
        let args = request.json(1).as_array().cloned().unwrap_or_default();
        let req = request.req;
        if id == "vscode.diff" {
            return self.open_diff(args, req, cx);
        }
        self.run_built_in(&id, &args, cx);
        self.reply(req, Value::Null);
    }

    /// Whether an extension registered command `id`.
    pub fn command_registered(&self, id: &str) -> bool {
        self.link().is_some_and(|linked| linked.shared.lock().unwrap().commands.contains(id))
    }

    /// Runs command `id` from the window (a link, a status bar item, the command list).
    pub fn run_command(&mut self, id: &str, args: Vec<Value>, cx: &mut Context<Self>) {
        if self.command_registered(id) || self.command_contributed(id) {
            return self.run_extension_command(id, args, cx);
        }
        if id == "vscode.diff" {
            return self.open_diff(args, None, cx);
        }
        self.run_built_in(id, &args, cx);
    }

    fn command_contributed(&self, id: &str) -> bool {
        self.contributions.commands.iter().any(|command| command.id == id)
    }

    /// Context keys plus the platform keys, for palette and keybinding `when` clauses.
    pub fn when_keys(&self) -> HashMap<String, Value> {
        let mut context = self.context_keys();
        when::add_platform_keys(&mut context);
        context
    }

    /// The contributed commands the command palette lists now.
    pub fn palette_commands(&self) -> Vec<ContributedCommand> {
        let context = self.when_keys();
        self.contributions.commands.iter().filter(|command| command.in_palette(&context)).cloned().collect()
    }

    /// Activates `onCommand:<id>`, then runs the command in the host. The host takes both in this order.
    fn run_extension_command(&mut self, id: &str, args: Vec<Value>, cx: &mut Context<Self>) {
        let Some(linked) = self.link() else { return };
        linked.handle.activate_by_event(&format!("onCommand:{id}"));
        let mut call = vec![json!(id)];
        call.extend(args);
        let Ok(bytes) = serde_json::to_vec(&call) else { return };
        // Buffers only cross with `send`, which gives no answer back.
        if bytes.windows(9).any(|window| window == b"$vsbuffer") {
            return self.send("ExtHostCommands", "$executeContributedCommand", call);
        }
        let (sender, answer) = oneshot::channel();
        let call_id = linked.handle.allocate_call_id();
        linked.handle.send_call(call_id, "ExtHostCommands", "$executeContributedCommand", bytes, COMMAND_TIMEOUT, Box::new(move |result| drop(sender.send(result))));
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let Ok(CallResult::Err(error)) = answer.await else { return };
            let message = error.as_ref().and_then(|error| error["message"].as_str()).unwrap_or("unknown error").to_owned();
            if message != "Canceled" {
                this.update(cx, |this, cx| this.show_command_error(&id, &message, cx)).ok();
            }
        })
        .detach();
    }

    /// An error notice, like the ones extensions show themselves; it goes away after 10 s.
    fn show_command_error(&mut self, command: &str, message: &str, cx: &mut Context<Self>) {
        let id = NEXT_COMMAND_NOTICE.fetch_add(1, Ordering::Relaxed);
        let text = format!("Command {command} failed: {message}");
        self.notices.list.push(Notice { id, severity: 3, text, detail: String::new(), buttons: Vec::new(), req: None, progress: None, source: None, shown: std::time::Instant::now() });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(10)).await;
            this.update(cx, |this, cx| this.dismiss_notice(id, None, cx)).ok();
        })
        .detach();
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
    }

    /// An `ICommandDto` (`{ id, arguments }`) from a status bar item or a notice.
    pub fn run_command_dto(&mut self, command: &Value, cx: &mut Context<Self>) {
        let id = command["id"].as_str().or(command["command"].as_str()).unwrap_or_default().to_owned();
        let args = command["arguments"].as_array().cloned().unwrap_or_default();
        self.run_command(&id, args, cx);
    }

    fn run_built_in(&mut self, id: &str, args: &[Value], cx: &mut Context<Self>) {
        let arg = |index: usize| args.get(index).cloned().unwrap_or(Value::Null);
        match id {
            // `vscode.openWith(uri, viewType)`: a custom editor an extension brings (a flow designer, an image editor).
            "vscode.openWith" if self.open_with_custom_editor(&arg(0), &arg(1), cx) => {}
            "vscode.open" | "vscode.openWith" => self.open_uri(&arg(0), false, cx),
            "revealFileInOS" => {
                if let Some(path) = file_path(&arg(0)) {
                    cx.reveal_path(&path);
                }
            }
            _ => {
                // `workbench.view.extension.<container>` and `<view or container>.focus` show a container.
                let target = id.strip_prefix("workbench.view.extension.").or_else(|| id.strip_suffix(".focus")).unwrap_or_default();
                if let Some(container) = self.container_for(target) {
                    cx.emit(ExtHostEvent::RevealContainer(container));
                }
            }
        }
    }

    fn container_for(&self, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        if self.contributions.containers.iter().any(|container| container.id == id) {
            return Some(id.to_owned());
        }
        self.container_of_view(id)
    }

    /// `vscode.open`: a file opens in the editor, a web address in the browser.
    pub(crate) fn open_uri(&mut self, uri: &Value, preserve_focus: bool, cx: &mut Context<Self>) {
        if let Some(path) = file_path(uri) {
            cx.emit(ExtHostEvent::OpenFile { path, line: None, preserve_focus });
            return;
        }
        let text = uri.as_str().map(str::to_owned).unwrap_or_else(|| uri_text(uri));
        if text.starts_with("http://") || text.starts_with("https://") {
            cx.open_url(&text);
        }
    }

    /// `vscode.diff(left, right, title)`: each side's text (a file, or from the extension's content provider)
    /// opens in Mirai's diff view.
    fn open_diff(&mut self, args: Vec<Value>, req: Option<u32>, cx: &mut Context<Self>) {
        let title = args.get(2).and_then(Value::as_str).unwrap_or("Diff").to_owned();
        let left = self.side_file(args.first().cloned().unwrap_or(Value::Null));
        let right = self.side_file(args.get(1).cloned().unwrap_or(Value::Null));
        cx.spawn(async move |this, cx| {
            let sides = cx.background_executor().spawn(async move { (left(), right()) }).await;
            this.update(cx, |this, cx| {
                if let (Some(left), Some(right)) = sides {
                    cx.emit(ExtHostEvent::OpenDiff { left, right, title });
                }
                this.reply(req, Value::Null);
            })
            .ok();
        })
        .detach();
    }

    /// A function that gives one diff side as a file on disk (run it off the UI thread).
    fn side_file(&self, uri: Value) -> impl FnOnce() -> Option<PathBuf> + Send + 'static {
        let provider = uri["scheme"].as_str().and_then(|scheme| self.link().as_ref().and_then(|linked| linked.shared.lock().unwrap().content_provider_for(scheme)));
        let handle = self.link().as_ref().map(|linked| linked.handle.clone());
        move || {
            if let Some(path) = file_path(&uri) {
                return Some(path);
            }
            let (provider, handle) = (provider?, handle?);
            let args = serde_json::to_vec(&json!([provider, uri])).ok()?;
            let (_, answer) = handle.call("ExtHostDocumentContentProviders", "$provideTextDocumentContent", args, Duration::from_secs(15));
            let CallResult::Ok(vscode_exthost::rpc::Reply::Json(text)) = answer.recv().ok()? else { return None };
            let name = uri["path"].as_str().unwrap_or("untitled").rsplit('/').next().unwrap_or("untitled").to_owned();
            let folder = std::env::temp_dir().join("mirai-extension-diffs");
            std::fs::create_dir_all(&folder).ok()?;
            let file = folder.join(format!("{}-{name}", std::process::id() as u64 * 1000 + rand_suffix()));
            std::fs::write(&file, text.as_str().unwrap_or_default()).ok()?;
            Some(file)
        }
    }
}

fn rand_suffix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.subsec_nanos() as u64 % 1000).unwrap_or(0)
}

/// The file a `file` `UriComponents` names.
pub(crate) fn file_path(uri: &Value) -> Option<PathBuf> {
    if uri["scheme"].as_str() != Some("file") {
        return None;
    }
    let path = uri["path"].as_str()?;
    Some(ext_webview::uri::fs_path(uri["authority"].as_str().unwrap_or_default(), path))
}

fn uri_text(uri: &Value) -> String {
    let text = |key: &str| uri[key].as_str().unwrap_or_default().to_owned();
    let mut out = format!("{}://{}{}", text("scheme"), text("authority"), text("path"));
    if !text("query").is_empty() {
        out.push('?');
        out.push_str(&text("query"));
    }
    out
}
