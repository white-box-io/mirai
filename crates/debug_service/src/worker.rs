//! The debug service worker thread: owns the session, the breakpoint store and the debug model.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use serde_json::Value;
use vscode_debug::dap::AdapterOutput;
use vscode_debug::model::{BreakpointData, DebugModel, uri_string};
use vscode_debug::uri::{file_path_of, file_uri};

use crate::adapters;
use crate::breakpoints::{Breakpoint, BreakpointStore};
use crate::commands::Command;
use crate::events::{DebugEvent, Reply, VerifiedBreakpoint};
use crate::session::{LiveSession, StepResult};
use crate::transport::{AdapterLaunch, AdapterLauncher, free_port};

pub(crate) enum Input {
    Command(Command),
    Adapter { generation: u64, output: AdapterOutput },
}

pub(crate) fn spawn(project_root: PathBuf, launcher: AdapterLauncher) -> (Sender<Input>, Receiver<DebugEvent>) {
    let (input_tx, input_rx) = mpsc::channel();
    let (events_tx, events_rx) = mpsc::channel();
    let worker_tx = input_tx.clone();
    let store_root = project_root.clone();
    let _ = thread::Builder::new().name("debug-service".into()).spawn(move || {
        let mut worker = Worker {
            project_root,
            adapter_mains: HashMap::new(),
            launcher,
            breakpoints: BreakpointStore::new(store_root),
            model: DebugModel::default(),
            session: None,
            parent: None,
            generation: 0,
            events: events_tx,
            input_tx: worker_tx,
        };
        worker.run(input_rx);
    });
    (input_tx, events_rx)
}

struct Worker {
    project_root: PathBuf,
    adapter_mains: HashMap<String, PathBuf>,
    launcher: AdapterLauncher,
    breakpoints: BreakpointStore,
    model: DebugModel,
    /// The user-facing session: the child once a child exists, else the root.
    session: Option<LiveSession>,
    /// The root adapter kept alive while its child session is running.
    parent: Option<LiveSession>,
    generation: u64,
    events: Sender<DebugEvent>,
    input_tx: Sender<Input>,
}

impl Worker {
    fn run(&mut self, receiver: Receiver<Input>) {
        while let Ok(input) = receiver.recv() {
            match input {
                Input::Command(Command::Shutdown) => break,
                Input::Command(command) => self.on_command(command),
                Input::Adapter { generation, output } => self.on_adapter(generation, output),
            }
        }
        self.stop_session();
        let _ = self.breakpoints.save();
    }

    fn emit(&self, events: Vec<DebugEvent>) {
        for event in events {
            let _ = self.events.send(event);
        }
    }

    fn on_adapter(&mut self, generation: u64, output: AdapterOutput) {
        if self.session.as_ref().is_some_and(|session| session.generation == generation) {
            let result = {
                let session = self.session.as_mut().expect("checked above");
                match output {
                    AdapterOutput::Message(message) => session.adapter_message(&message, &mut self.model),
                    AdapterOutput::Garbled(error) => StepResult {
                        events: vec![DebugEvent::Output { category: "stderr".into(), text: error }],
                        ..Default::default()
                    },
                    AdapterOutput::Closed => session.adapter_closed(&mut self.model),
                }
            };
            self.apply_step(result);
            return;
        }
        if self.parent.as_ref().is_some_and(|parent| parent.generation == generation) && matches!(output, AdapterOutput::Closed) {
            self.stop_session();
        }
    }

    fn apply_step(&mut self, result: StepResult) {
        if result.initialized {
            self.sync_exception_filters();
        }
        let mut events = result.events;
        if result.breakpoints_changed {
            events.push(DebugEvent::BreakpointsVerified(self.verified_snapshot()));
        }
        let ended = self.session.as_ref().is_some_and(LiveSession::is_ended);
        let child_config = result.child_config;
        self.emit(events);
        if let Some(config) = child_config {
            if ended {
                self.finish_active();
            } else {
                self.start_child(config);
            }
        } else if ended {
            self.finish_active();
        }
    }

    fn on_command(&mut self, command: Command) {
        match command {
            Command::Shutdown => {}
            Command::Start { config, reply } => {
                let result = self.start_session(config);
                let _ = reply.send(result);
            }
            Command::Stop { reply } => {
                self.stop_session();
                let _ = reply.send(Ok(()));
            }
            Command::Restart { config, reply } => {
                self.stop_session();
                let result = self.start_session(config);
                let _ = reply.send(result);
            }
            Command::Continue { thread, reply } => self.session_command(reply, |session| session.command_step("continue", thread)),
            Command::Pause { thread, reply } => self.session_command(reply, |session| session.command_step("pause", thread)),
            Command::Step { kind, thread, reply } => self.session_command(reply, |session| session.command_step(kind.dap_command(), thread)),
            Command::Threads { reply } => self.session_reply(reply, |session, reply| session.threads(reply)),
            Command::StackFrames { thread, reply } => self.session_reply(reply, |session, reply| session.stack_frames(thread, reply)),
            Command::Scopes { frame, reply } => self.session_reply(reply, |session, reply| session.scopes(frame, reply)),
            Command::Variables { reference, reply } => self.session_reply(reply, |session, reply| session.variables(reference, reply)),
            Command::Evaluate { expression, frame, context, reply } => {
                self.session_reply(reply, |session, reply| session.evaluate(&expression, frame, &context, reply));
            }
            Command::AddWatch { name, reply } => {
                let id = self.model.add_watch_expression(&name);
                let _ = reply.send(Ok(id));
            }
            Command::RemoveWatch { id, reply } => {
                self.model.remove_watch_expressions(Some(&id));
                let _ = reply.send(Ok(()));
            }
            Command::WatchExpressions { reply } => {
                let _ = reply.send(Ok(self.model.watch_expressions.clone()));
            }
            Command::EvaluateWatches { frame, reply } => {
                let watches = self.model.watch_expressions.clone();
                self.session_reply(reply, |session, reply| session.evaluate_watches(frame, &watches, reply));
            }
            Command::SetBreakpoints { file, breakpoints, reply } => self.set_breakpoints(file, breakpoints, reply),
            Command::AddBreakpoint { breakpoint, reply } => self.add_breakpoint(breakpoint, reply),
            Command::RemoveBreakpoint { id, reply } => self.remove_breakpoint(&id, reply),
            Command::SetBreakpointEnabled { id, enabled, reply } => self.set_breakpoint_enabled(&id, enabled, reply),
            Command::Breakpoints { reply } => {
                let _ = reply.send(Ok(self.breakpoints.breakpoints()));
            }
            Command::ExceptionFilters { reply } => {
                let _ = reply.send(Ok(self.breakpoints.exception_filters()));
            }
            Command::SetExceptionFilter { filter, enabled, reply } => self.set_exception_filter(&filter, enabled, reply),
            Command::SetAdapterMain { adapter, path, reply } => {
                self.adapter_mains.insert(adapter, path);
                let _ = reply.send(Ok(()));
            }
            Command::ResolveAdapter { config, reply } => {
                let result = self.resolve_adapter(&config).map(|launch| launch.command);
                let _ = reply.send(result);
            }
        }
    }

    fn session_command(&mut self, reply: Reply<()>, action: impl FnOnce(&mut LiveSession) -> Result<(), String>) {
        let result = match self.session.as_mut() {
            Some(session) if !session.is_ended() => action(session),
            _ => Err("No active debug session.".into()),
        };
        let _ = reply.send(result);
    }

    fn session_reply<T>(&mut self, reply: Reply<T>, action: impl FnOnce(&mut LiveSession, Reply<T>)) {
        match self.session.as_mut() {
            Some(session) if !session.is_ended() => action(session, reply),
            _ => {
                let _ = reply.send(Err("No active debug session.".into()));
            }
        }
    }

    fn stop_session(&mut self) {
        if let Some(mut session) = self.session.take() {
            let result = session.stop();
            self.emit(result.events);
        }
        if let Some(mut parent) = self.parent.take() {
            let _ = parent.stop();
        }
    }

    fn finish_active(&mut self) {
        self.session = None;
        if let Some(mut parent) = self.parent.take() {
            let _ = parent.stop();
        }
    }

    /// A VS Code extension's adapter for a type no built-in adapter takes (`crate::external`).
    fn external_adapter(&self, config: &Value) -> Option<Result<crate::external::Started, String>> {
        let kind = config["type"].as_str().unwrap_or_default();
        let custom = config["debugAdapterPath"].as_str().is_some_and(|path| !path.is_empty());
        if custom || adapters::is_registered(kind) {
            return None;
        }
        crate::external::start(config, &self.project_root)
    }

    fn resolve_adapter(&self, config: &Value) -> Result<AdapterLaunch, String> {
        let kind = config["type"].as_str().unwrap_or_default();
        let custom = config["debugAdapterPath"].as_str().is_some_and(|path| !path.is_empty());
        if !custom && let Some(spec) = adapters::spec_for(kind) {
            let main = self.adapter_mains.get(spec.adapter).ok_or_else(|| format!("The debug adapter for \"{kind}\" is not installed yet."))?;
            return match spec.transport {
                adapters::AdapterTransport::Stdio => Ok(AdapterLaunch { command: adapters::command_for(kind, main)?, tcp_port: None }),
                adapters::AdapterTransport::Tcp => {
                    let port = free_port()?;
                    let command = adapters::command_for_tcp(kind, main, port)?;
                    Ok(AdapterLaunch { command, tcp_port: Some(port) })
                }
            };
        }
        Ok(AdapterLaunch { command: vscode_debug::dap::adapter_for(config)?, tcp_port: None })
    }

    fn start_session(&mut self, config: Value) -> Result<(), String> {
        let (started, config) = match self.external_adapter(&config) {
            Some(Ok(crate::external::Started::Adapter { start, config })) => (start, config),
            Some(Ok(crate::external::Started::Cancelled)) => return Err("The debugger's extension cancelled this launch.".into()),
            Some(Err(error)) => return Err(error),
            None => {
                let launch = self.resolve_adapter(&config)?;
                ((self.launcher)(&launch, &self.project_root)?, config)
            }
        };
        let generation = self.start_pump(started.output)?;
        self.reset_model_for_session();
        let mut session = LiveSession::new(generation, config, started.connection, started.child_connector);
        if let Err(error) = session.start() {
            let result = session.stop();
            self.emit(result.events);
            return Err(error);
        }
        self.session = Some(session);
        Ok(())
    }

    fn start_pump(&mut self, output: Receiver<AdapterOutput>) -> Result<u64, String> {
        self.generation += 1;
        let generation = self.generation;
        let input_tx = self.input_tx.clone();
        thread::Builder::new()
            .name("debug-adapter-pump".into())
            .spawn(move || {
                while let Ok(output) = output.recv() {
                    let closed = matches!(output, AdapterOutput::Closed);
                    if input_tx.send(Input::Adapter { generation, output }).is_err() {
                        break;
                    }
                    if closed {
                        break;
                    }
                }
            })
            .map_err(|error| format!("Couldn't start the adapter pump: {error}"))?;
        Ok(generation)
    }

    fn start_child(&mut self, config: Value) {
        let connection = match self.session.as_mut() {
            Some(parent) => parent.connect_child(),
            None => Err("No parent debug session to start a child from.".to_owned()),
        };
        let (adapter, output) = match connection {
            Ok(connection) => connection,
            Err(error) => {
                self.emit(vec![DebugEvent::Output { category: "stderr".into(), text: error }]);
                return;
            }
        };
        let generation = match self.start_pump(output) {
            Ok(generation) => generation,
            Err(error) => {
                self.emit(vec![DebugEvent::Output { category: "stderr".into(), text: error }]);
                return;
            }
        };
        self.reset_model_for_session();
        let mut child = LiveSession::new(generation, config, adapter, None);
        if let Err(error) = child.start() {
            let result = child.stop();
            let mut events = result.events;
            events.push(DebugEvent::Output { category: "stderr".into(), text: error });
            self.finish_active();
            self.emit(events);
            return;
        }
        let parent = self.session.replace(child);
        self.parent = parent;
    }

    fn reset_model_for_session(&mut self) {
        let watches = std::mem::take(&mut self.model.watch_expressions);
        self.model = DebugModel::default();
        self.model.watch_expressions = watches;
        self.model.breakpoints_activated = true;
        let breakpoints = self.breakpoints.breakpoints();
        for breakpoint in &breakpoints {
            add_model_breakpoint(&mut self.model, breakpoint);
        }
    }

    fn sync_exception_filters(&mut self) {
        let filters: Vec<(String, String, bool)> = self.model.exception_breakpoints.iter().map(|bp| (bp.filter.clone(), bp.label.clone(), bp.base.enabled)).collect();
        let mut added = false;
        for (filter, label, default_enabled) in &filters {
            if self.breakpoints.observe_filter(filter, label, *default_enabled) {
                added = true;
            }
        }
        let stored = self.breakpoints.exception_filters();
        for (filter, _, _) in &filters {
            let Some(entry) = stored.iter().find(|known| known.filter == *filter) else { continue };
            let ids: Vec<String> = self.model.exception_breakpoints.iter().filter(|bp| bp.filter == *filter).map(|bp| bp.base.id.clone()).collect();
            for id in ids {
                self.model.set_enablement(&id, entry.enabled);
            }
        }
        if added {
            let _ = self.breakpoints.save();
        }
    }

    fn verified_snapshot(&mut self) -> Vec<VerifiedBreakpoint> {
        let stored = self.breakpoints.breakpoints();
        let live = self.session.as_ref().is_some_and(|session| !session.is_ended());
        let mut snapshot = Vec::new();
        for breakpoint in &self.model.breakpoints {
            let id = breakpoint.id().to_owned();
            let known = stored.iter().find(|known| known.id == id);
            let file = known.map(|bp| bp.file.clone()).or_else(|| file_path_of(&breakpoint.uri_string())).unwrap_or_default();
            snapshot.push(VerifiedBreakpoint {
                id,
                file,
                line: breakpoint.line_number(),
                verified: live && breakpoint.verified(false),
                message: breakpoint.message(false),
            });
        }
        for breakpoint in stored.iter().filter(|known| !self.model.breakpoints.iter().any(|model| model.id() == known.id)) {
            snapshot.push(VerifiedBreakpoint {
                id: breakpoint.id.clone(),
                file: breakpoint.file.clone(),
                line: breakpoint.line,
                verified: false,
                message: None,
            });
        }
        snapshot
    }

    fn rebuild_file_in_model(&mut self, file: &str) {
        let uri = file_uri(Path::new(file));
        let uri_text = uri_string(&uri);
        let old_ids: Vec<String> = self.model.breakpoints_in(&uri_text).map(|breakpoint| breakpoint.id().to_owned()).collect();
        if !old_ids.is_empty() {
            self.model.remove_breakpoints(&old_ids);
        }
        let stored: Vec<Breakpoint> = self.breakpoints.breakpoints().into_iter().filter(|breakpoint| breakpoint.file == file).collect();
        for breakpoint in &stored {
            add_model_breakpoint(&mut self.model, breakpoint);
        }
    }

    fn after_file_change(&mut self, file: &str) {
        let uri_text = uri_string(&file_uri(Path::new(file)));
        let pending = match self.session.as_mut() {
            Some(session) if !session.is_ended() => session.update_file_breakpoints(&self.model, &uri_text).unwrap_or(false),
            _ => false,
        };
        if !pending {
            let snapshot = self.verified_snapshot();
            self.emit(vec![DebugEvent::BreakpointsVerified(snapshot)]);
        }
    }

    fn set_breakpoints(&mut self, file: String, breakpoints: Vec<Breakpoint>, reply: Reply<Vec<Breakpoint>>) {
        let returned = self.breakpoints.replace_file_breakpoints(&file, breakpoints);
        let _ = self.breakpoints.save();
        self.rebuild_file_in_model(&file);
        let _ = reply.send(Ok(returned));
        self.after_file_change(&file);
    }

    fn add_breakpoint(&mut self, breakpoint: Breakpoint, reply: Reply<Breakpoint>) {
        let added = self.breakpoints.add_breakpoint(breakpoint);
        let _ = self.breakpoints.save();
        let file = added.file.clone();
        self.rebuild_file_in_model(&file);
        let _ = reply.send(Ok(added));
        self.after_file_change(&file);
    }

    fn remove_breakpoint(&mut self, id: &str, reply: Reply<()>) {
        match self.breakpoints.remove_breakpoint(id) {
            Some(removed) => {
                let _ = self.breakpoints.save();
                self.rebuild_file_in_model(&removed.file);
                let _ = reply.send(Ok(()));
                self.after_file_change(&removed.file);
            }
            None => {
                let _ = reply.send(Err(format!("No breakpoint \"{id}\".")));
            }
        }
    }

    fn set_breakpoint_enabled(&mut self, id: &str, enabled: bool, reply: Reply<()>) {
        match self.breakpoints.set_enabled(id, enabled) {
            Some(breakpoint) => {
                let _ = self.breakpoints.save();
                self.rebuild_file_in_model(&breakpoint.file);
                let _ = reply.send(Ok(()));
                self.after_file_change(&breakpoint.file);
            }
            None => {
                let _ = reply.send(Err(format!("No breakpoint \"{id}\".")));
            }
        }
    }

    fn set_exception_filter(&mut self, filter: &str, enabled: bool, reply: Reply<()>) {
        if self.breakpoints.set_exception_filter(filter, enabled).is_none() {
            let _ = reply.send(Err(format!("No exception filter \"{filter}\".")));
            return;
        }
        let _ = self.breakpoints.save();
        let ids: Vec<String> = self.model.exception_breakpoints.iter().filter(|bp| bp.filter == filter).map(|bp| bp.base.id.clone()).collect();
        for id in ids {
            self.model.set_enablement(&id, enabled);
        }
        let enabled_filters: Vec<String> = self
            .breakpoints
            .exception_filters()
            .into_iter()
            .filter(|entry| entry.enabled)
            .map(|entry| entry.filter)
            .collect();
        match self.session.as_mut() {
            Some(session) if !session.is_ended() => session.update_exception_filters(enabled_filters, reply),
            _ => {
                let _ = reply.send(Ok(()));
            }
        }
    }
}

fn add_model_breakpoint(model: &mut DebugModel, breakpoint: &Breakpoint) {
    let uri = file_uri(Path::new(&breakpoint.file));
    let data = BreakpointData {
        id: Some(breakpoint.id.clone()),
        line: breakpoint.line,
        column: None,
        enabled: breakpoint.enabled,
        condition: breakpoint.condition.clone(),
        hit_condition: breakpoint.hit_count.clone(),
        log_message: breakpoint.log_message.clone(),
        mode: None,
        mode_label: None,
        triggered_by: None,
    };
    model.add_breakpoints(&uri, vec![data]);
}
