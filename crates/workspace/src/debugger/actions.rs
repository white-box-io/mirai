//! Debugger actions on MiraiWindow: service lifetime, launch, stepping, frames, variables and watches.

use std::path::PathBuf;
use std::sync::Arc;

use debug_service::{DebugService, Request};
use gpui_kit::*;
use serde_json::Value;

use super::editor_link;
use super::event_pump;
use super::state::DebuggerStatus;
use crate::MiraiWindow;

pub(super) async fn await_request<T>(request: Request<T>) -> Result<T, String> {
    match request.await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(error),
        Err(_) => Err("Debug service stopped".to_string()),
    }
}

pub(super) fn set_error(this: &mut MiraiWindow, message: String, cx: &mut Context<MiraiWindow>) {
    this.debugger.status = DebuggerStatus::Error(message);
    cx.notify();
}

fn adapter_id_for_type(debug_type: &str) -> Option<&'static str> {
    use vscode_ext::debug_adapters::{JS_DEBUG_ID, PHP_DEBUG_ID};
    match debug_type {
        "php" => Some(PHP_DEBUG_ID),
        "pwa-node" | "node" | "pwa-chrome" | "chrome" | "pwa-msedge" | "msedge" => Some(JS_DEBUG_ID),
        _ => None,
    }
}

fn adapter_label(adapter_id: &str) -> String {
    vscode_ext::debug_adapters::known_adapters()
        .iter()
        .find(|adapter| adapter.id == adapter_id)
        .map(|adapter| adapter.label.to_string())
        .unwrap_or_else(|| adapter_id.to_string())
}

impl MiraiWindow {
    /// The project's debug service, created lazily; the event pump starts once per service.
    pub(crate) fn debug_service(&mut self, cx: &mut Context<Self>) -> Arc<DebugService> {
        if self.debugger.project_root != self.project_root {
            self.debugger.reset_for(&self.project_root);
        }
        if let Some(service) = self.debugger.service.clone() {
            return service;
        }
        let root = self.project_root.clone();
        crate::extension_debug::install_extension_debuggers();
        let service = Arc::new(DebugService::new(PathBuf::from(&root)));
        self.debugger.service = Some(service.clone());
        self.debugger.event_task = Some(event_pump::start(service.clone(), cx));
        self.load_saved_debugger_state(service.clone(), root, cx);
        service
    }

    fn load_saved_debugger_state(&mut self, service: Arc<DebugService>, root: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let breakpoints = await_request(service.breakpoints()).await;
            let filters = await_request(service.exception_filters()).await;
            let _ = this.update(cx, |this, cx| {
                if this.debugger.project_root != root { return; }
                if let Ok(breakpoints) = breakpoints {
                    this.debugger.breakpoints = breakpoints;
                    editor_link::sync_breakpoints(this, cx);
                }
                if let Ok(filters) = filters { this.debugger.exception_filters = filters; }
                cx.notify();
            });
        }).detach();
    }

    /// Called when the Run and Debug view shows: loads saved breakpoints (so the gutter shows them)
    /// and the launch configurations once, off the UI thread.
    pub(crate) fn ensure_debug_view_ready(&mut self, cx: &mut Context<Self>) {
        let _ = self.debug_service(cx);
        if self.debugger.configs_loaded || self.debugger.configs_loading { return; }
        self.debugger.configs_loading = true;
        let root = self.project_root.clone();
        let path = PathBuf::from(&root);
        let loading = cx.background_spawn(async move { debug_service::configs::load(&path) });
        cx.spawn(async move |this, cx| {
            let launch = loading.await;
            let _ = this.update(cx, |this, cx| {
                if this.debugger.project_root != root { return; }
                this.debugger.configs_loading = false;
                // Also marked loaded when there is no launch.json, so render doesn't retry in a loop;
                // Start reads the file again while the list is empty.
                this.debugger.configs_loaded = true;
                if let Ok(launch) = launch {
                    this.debugger.launch_configs = launch.configurations;
                    if this.debugger.selected_config >= this.debugger.launch_configs.len() {
                        this.debugger.selected_config = 0;
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(crate) fn debug_start(&mut self, cx: &mut Context<Self>) {
        let _ = self.debug_service(cx);
        let load_configs = (!self.debugger.configs_loaded || self.debugger.launch_configs.is_empty()).then(|| {
            let root = PathBuf::from(&self.project_root);
            cx.background_spawn(async move { debug_service::configs::load(&root) })
        });
        cx.spawn(async move |this, cx| {
            if let Some(loading) = load_configs {
                match loading.await {
                    Ok(launch) => {
                        let updated = this.update(cx, |this, cx| {
                            this.debugger.launch_configs = launch.configurations;
                            this.debugger.configs_loaded = true;
                            if this.debugger.selected_config >= this.debugger.launch_configs.len() {
                                this.debugger.selected_config = 0;
                            }
                            cx.notify();
                        });
                        if updated.is_err() { return; }
                    }
                    Err(error) => {
                        let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                        return;
                    }
                }
            }
            let Ok(config) = this.update(cx, |this, _| {
                this.debugger.launch_configs.get(this.debugger.selected_config).cloned()
            }) else { return; };
            let Some(config) = config else {
                let _ = this.update(cx, |this, cx| set_error(this, "No launch configuration selected".to_string(), cx));
                return;
            };
            let _ = this.update(cx, |this, cx| this.debug_start_config(config, cx));
        }).detach();
        cx.notify();
    }

    /// Starts debugging `config`: Mirai installs its built-in adapters (PHP, JavaScript) first when needed; a type a
    /// VS Code extension brings (Java, Python, MuleSoft, ...) starts through the extension host.
    pub(crate) fn debug_start_config(&mut self, config: Value, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        let debug_type = config.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
        let by_extension = adapter_id_for_type(&debug_type).is_none() && self.ext_host.read(cx).handles_debug_type(&debug_type);
        cx.spawn(async move |this, cx| {
            if debug_type.is_empty() {
                let _ = this.update(cx, |this, cx| set_error(this, "Launch configuration has no type".to_string(), cx));
                return;
            }
            if !by_extension {
                let Some(adapter_id) = adapter_id_for_type(&debug_type) else {
                    let _ = this.update(cx, |this, cx| set_error(this, format!("No installed extension debugs \"{debug_type}\""), cx));
                    return;
                };
                let label = adapter_label(adapter_id);
                if this.update(cx, |this, cx| {
                    this.debugger.status = DebuggerStatus::Installing(label);
                    cx.notify();
                }).is_err() { return; }
                let adapter = cx.background_executor().spawn(async move {
                    vscode_ext::debug_adapters::ensure_adapter(adapter_id)
                }).await;
                let adapter = match adapter {
                    Ok(adapter) => adapter,
                    Err(error) => {
                        let _ = this.update(cx, |this, cx| set_error(this, format!("Could not install debug adapter: {error:#}"), cx));
                        return;
                    }
                };
                for adapter_type in &adapter.debug_types {
                    if let Err(error) = await_request(service.set_adapter_main(adapter_type, adapter.program.clone())).await {
                        let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                        return;
                    }
                }
            }
            if this.update(cx, |this, cx| {
                this.debugger.status = DebuggerStatus::Starting;
                cx.notify();
            }).is_err() { return; }
            match await_request(service.start(config)).await {
                Ok(()) => {
                    let _ = this.update(cx, |this, cx| {
                        if matches!(this.debugger.status, DebuggerStatus::Starting) {
                            this.debugger.status = DebuggerStatus::Running;
                        }
                        cx.notify();
                    });
                }
                Err(error) => { let _ = this.update(cx, |this, cx| set_error(this, error, cx)); }
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_stop(&mut self, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            match await_request(service.stop()).await {
                Ok(()) => {
                    let _ = this.update(cx, |this, cx| {
                        this.debugger.status = DebuggerStatus::Idle;
                        this.debugger.clear_session();
                        editor_link::clear_paused(this, cx);
                        cx.notify();
                    });
                }
                Err(error) => { let _ = this.update(cx, |this, cx| set_error(this, error, cx)); }
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_restart(&mut self, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        let Some(config) = self.debugger.launch_configs.get(self.debugger.selected_config).cloned() else {
            set_error(self, "No launch configuration selected".to_string(), cx);
            return;
        };
        self.debugger.status = DebuggerStatus::Starting;
        cx.spawn(async move |this, cx| {
            match await_request(service.restart(config)).await {
                Ok(()) => {
                    let _ = this.update(cx, |this, cx| {
                        if matches!(this.debugger.status, DebuggerStatus::Starting) {
                            this.debugger.status = DebuggerStatus::Running;
                        }
                        cx.notify();
                    });
                }
                Err(error) => { let _ = this.update(cx, |this, cx| set_error(this, error, cx)); }
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_continue(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.active_thread() else {
            set_error(self, "No active debug thread".to_string(), cx);
            return;
        };
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.continue_execution(thread)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_pause(&mut self, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        let known_thread = self.active_thread();
        cx.spawn(async move |this, cx| {
            let thread = match known_thread {
                Some(thread) => Some(thread),
                None => match await_request(service.threads()).await {
                    Ok(threads) => threads.first().map(|thread| thread.id),
                    Err(error) => {
                        let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                        return;
                    }
                },
            };
            let Some(thread) = thread else {
                let _ = this.update(cx, |this, cx| set_error(this, "No active debug thread".to_string(), cx));
                return;
            };
            if let Err(error) = await_request(service.pause(thread)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_step_over(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.paused_thread() else {
            set_error(self, "Debugger is not paused".to_string(), cx);
            return;
        };
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.step_over(thread)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_step_in(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.paused_thread() else {
            set_error(self, "Debugger is not paused".to_string(), cx);
            return;
        };
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.step_in(thread)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_step_out(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.paused_thread() else {
            set_error(self, "Debugger is not paused".to_string(), cx);
            return;
        };
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.step_out(thread)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_select_frame(&mut self, frame_id: i64, cx: &mut Context<Self>) {
        self.debugger.selected_frame = Some(frame_id);
        self.debugger.scopes.clear();
        self.debugger.watch_results.clear();
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            let (scopes, watches) = futures::join!(
                await_request(service.scopes(frame_id)),
                await_request(service.evaluate_watches(frame_id)),
            );
            let _ = this.update(cx, |this, cx| {
                if this.debugger.selected_frame != Some(frame_id) { return; }
                match scopes {
                    Ok(scopes) => this.debugger.scopes = scopes,
                    Err(error) => this.debugger.push_console(format!("Debugger: {error}")),
                }
                match watches {
                    Ok(watches) => this.debugger.watch_results = watches,
                    Err(error) => this.debugger.push_console(format!("Debugger: {error}")),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_expand_variables(&mut self, reference: i64, cx: &mut Context<Self>) {
        if self.debugger.variables.contains_key(&reference) {
            cx.notify();
            return;
        }
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            match await_request(service.variables(reference)).await {
                Ok(variables) => {
                    let _ = this.update(cx, |this, cx| {
                        this.debugger.variables.insert(reference, variables);
                        cx.notify();
                    });
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.debugger.push_console(format!("Debugger: {error}"));
                        cx.notify();
                    });
                }
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_add_watch(&mut self, expression: String, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.add_watch_expression(&expression)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                return;
            }
            let watches = await_request(service.watch_expressions()).await;
            let frame = this.update(cx, |this, _| this.debugger.selected_frame).ok().flatten();
            let results = match frame {
                Some(frame) => await_request(service.evaluate_watches(frame)).await.ok(),
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                match watches {
                    Ok(watches) => this.debugger.watches = watches,
                    Err(error) => this.debugger.push_console(format!("Debugger: {error}")),
                }
                if let Some(results) = results { this.debugger.watch_results = results; }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_remove_watch(&mut self, id: String, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.remove_watch_expression(&id)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                return;
            }
            let watches = await_request(service.watch_expressions()).await;
            let frame = this.update(cx, |this, _| this.debugger.selected_frame).ok().flatten();
            let results = match frame {
                Some(frame) => await_request(service.evaluate_watches(frame)).await.ok(),
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                match watches {
                    Ok(watches) => this.debugger.watches = watches,
                    Err(error) => this.debugger.push_console(format!("Debugger: {error}")),
                }
                if let Some(results) = results { this.debugger.watch_results = results; }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_set_breakpoint_enabled(&mut self, id: String, enabled: bool, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.set_breakpoint_enabled(&id, enabled)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                return;
            }
            let listed = await_request(service.breakpoints()).await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(breakpoints) = listed {
                    this.debugger.breakpoints = breakpoints;
                    editor_link::sync_breakpoints(this, cx);
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_set_exception_filter(&mut self, name: String, enabled: bool, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = await_request(service.set_exception_filter(&name, enabled)).await {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                return;
            }
            let filters = await_request(service.exception_filters()).await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(filters) = filters { this.debugger.exception_filters = filters; }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn debug_evaluate_repl(&mut self, expression: String, cx: &mut Context<Self>) {
        self.debugger.push_console(format!("> {expression}"));
        let service = self.debug_service(cx);
        let frame = self.debugger.selected_frame;
        cx.spawn(async move |this, cx| {
            let result = await_request(service.evaluate_in(&expression, frame, "repl")).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(variable) => {
                        let text = if variable.value.is_empty() { variable.name } else { variable.value };
                        this.debugger.push_console(text);
                    }
                    Err(error) => this.debugger.push_console(error),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn pauses_thread(&self) -> bool {
        matches!(self.debugger.status, DebuggerStatus::Paused { .. })
    }

    fn paused_thread(&self) -> Option<i64> {
        match &self.debugger.status {
            DebuggerStatus::Paused { thread, .. } => Some(*thread),
            _ => None,
        }
    }

    fn active_thread(&self) -> Option<i64> {
        if self.pauses_thread() {
            return self.paused_thread();
        }
        self.debugger.threads.first().map(|thread| thread.id)
    }
}
