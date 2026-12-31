//! Debuggers from VS Code extensions in Mirai's Run and Debug view: the debug service starts a launch whose type an
//! extension brings (Java, Python, MuleSoft's `mule-xml-debugger`) through the extension host, and an extension's
//! `vscode.debug.startDebugging` and `stopDebugging` drive the same view.

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, Once};

use debug_service::external::{ExternalAdapter, set_provider};
use ext_host_ui::debug::{AdapterEvent, AdapterEvents, start_debug_adapter};
use ext_host_ui::{ExtHost, ExtHostEvent};
use gpui_kit::*;
use serde_json::{Value, json};
use vscode_debug::dap::AdapterOutput;

use crate::MiraiWindow;

/// Lets the debug service start extension debuggers; once per process.
pub(crate) fn install_extension_debuggers() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| set_provider(Arc::new(start_external)));
}

fn start_external(config: &Value, root: &Path) -> Option<Result<Option<ExternalAdapter>, String>> {
    let (sender, output) = channel();
    let events: AdapterEvents = Arc::new(move |event: AdapterEvent| {
        let _ = sender.send(match event {
            AdapterEvent::Message(message) => AdapterOutput::Message(message),
            AdapterEvent::Error(text) => AdapterOutput::Garbled(text),
            AdapterEvent::Exit(_) => AdapterOutput::Closed,
        });
    });
    let started = match start_debug_adapter(config, root, events)? {
        Ok(Some(started)) => started,
        Ok(None) => return Some(Ok(None)),
        Err(error) => return Some(Err(format!("The {} debugger could not start: {error}", config["type"].as_str().unwrap_or("extension's")))),
    };
    let (link, config) = started;
    let link = Arc::new(Mutex::new(link));
    let sending = link.clone();
    Some(Ok(Some(ExternalAdapter {
        send: Box::new(move |message: &Value| {
            sending.lock().unwrap().send(message);
            Ok(())
        }),
        close: Box::new(move || link.lock().unwrap().stop()),
        output,
        config,
    })))
}

/// The launch.json configuration called `name`.
fn named_config(root: &Path, name: &str) -> Option<Value> {
    let launch = debug_service::configs::load(root).ok()?;
    launch.configurations.into_iter().find(|config| config["name"] == name)
}

impl MiraiWindow {
    /// Handles the debug events of `host`; false for any other event.
    pub(crate) fn on_ext_debug_event(&mut self, host: &Entity<ExtHost>, event: &ExtHostEvent, cx: &mut Context<Self>) -> bool {
        match event {
            ExtHostEvent::StartDebugging { req, config } => {
                let req = *req;
                match config {
                    Value::String(name) => {
                        let (root, name, host) = (PathBuf::from(&self.project_root), name.clone(), host.clone());
                        cx.spawn(async move |this, cx| {
                            let found = cx.background_executor().spawn(async move { named_config(&root, &name) }).await;
                            let _ = this.update(cx, |this, cx| {
                                let started = found.is_some();
                                if let Some(config) = found {
                                    this.debug_start_config(config, cx);
                                }
                                host.read(cx).answer(req, json!(started));
                            });
                        })
                        .detach();
                    }
                    config => {
                        self.debug_start_config(config.clone(), cx);
                        host.read(cx).answer(req, json!(true));
                    }
                }
            }
            ExtHostEvent::StopDebugging { req } => {
                self.debug_stop(cx);
                host.read(cx).answer(*req, Value::Null);
            }
            _ => return false,
        }
        true
    }
}
