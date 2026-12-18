//! One `DebugService` per project. Every operation is sent to a worker thread; events arrive
//! on the service's event channel and requests answer through a oneshot receiver.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvError, RecvTimeoutError, TryRecvError};
use std::time::Duration;

use futures::channel::oneshot;
use serde_json::Value;
use vscode_debug::dap::AdapterCommand;
use vscode_debug::model::WatchExpression;
use vscode_debug::session::{StackFrame, Thread, Variable};

use crate::breakpoints::{Breakpoint, ExceptionFilter};
use crate::commands::{Command, StepKind};
use crate::events::{DebugEvent, Reply, Request, Scope, WatchResult};
use crate::transport::{AdapterLauncher, process_launcher};
use crate::worker::{self, Input};

#[cfg(test)]
mod tests;

pub struct DebugService {
    project_root: PathBuf,
    commands: mpsc::Sender<Input>,
    events: Receiver<DebugEvent>,
}

impl DebugService {
    /// A service for `project_root` that runs installed adapters with node.
    pub fn new(project_root: impl Into<PathBuf>) -> Self {
        let root = project_root.into();
        let (commands, events) = worker::spawn(root.clone(), process_launcher());
        DebugService { project_root: root, commands, events }
    }

    /// A service with a custom adapter launcher (tests use an in-process DAP peer).
    pub fn with_launcher(project_root: impl Into<PathBuf>, launcher: AdapterLauncher) -> Self {
        let root = project_root.into();
        let (commands, events) = worker::spawn(root.clone(), launcher);
        DebugService { project_root: root, commands, events }
    }

    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    pub fn events(&self) -> &Receiver<DebugEvent> {
        &self.events
    }

    pub fn try_recv_event(&self) -> Result<DebugEvent, TryRecvError> {
        self.events.try_recv()
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<DebugEvent, RecvTimeoutError> {
        self.events.recv_timeout(timeout)
    }

    pub fn recv_event(&self) -> Result<DebugEvent, RecvError> {
        self.events.recv()
    }

    fn request<T>(&self, build: impl FnOnce(Reply<T>) -> Command) -> Request<T> {
        let (sender, receiver) = oneshot::channel();
        let _ = self.commands.send(Input::Command(build(sender)));
        receiver
    }

    pub fn start(&self, config: Value) -> Request<()> {
        self.request(|reply| Command::Start { config, reply })
    }

    pub fn stop(&self) -> Request<()> {
        self.request(|reply| Command::Stop { reply })
    }

    pub fn restart(&self, config: Value) -> Request<()> {
        self.request(|reply| Command::Restart { config, reply })
    }

    pub fn continue_execution(&self, thread: i64) -> Request<()> {
        self.request(|reply| Command::Continue { thread, reply })
    }

    pub fn pause(&self, thread: i64) -> Request<()> {
        self.request(|reply| Command::Pause { thread, reply })
    }

    pub fn step_over(&self, thread: i64) -> Request<()> {
        self.request(|reply| Command::Step { kind: StepKind::Over, thread, reply })
    }

    pub fn step_in(&self, thread: i64) -> Request<()> {
        self.request(|reply| Command::Step { kind: StepKind::In, thread, reply })
    }

    pub fn step_out(&self, thread: i64) -> Request<()> {
        self.request(|reply| Command::Step { kind: StepKind::Out, thread, reply })
    }

    pub fn threads(&self) -> Request<Vec<Thread>> {
        self.request(|reply| Command::Threads { reply })
    }

    pub fn stack_frames(&self, thread: i64) -> Request<Vec<StackFrame>> {
        self.request(|reply| Command::StackFrames { thread, reply })
    }

    pub fn scopes(&self, frame: i64) -> Request<Vec<Scope>> {
        self.request(|reply| Command::Scopes { frame, reply })
    }

    /// Children of a scope or variable; callers expand lazily by its variables reference.
    pub fn variables(&self, reference: i64) -> Request<Vec<Variable>> {
        self.request(|reply| Command::Variables { reference, reply })
    }

    /// Evaluates an expression in the debug console on the given frame (or the top frame when None).
    pub fn evaluate(&self, expression: &str, frame: Option<i64>) -> Request<Variable> {
        self.evaluate_in(expression, frame, "repl")
    }

    /// Evaluates an expression with a DAP context (`repl`, `watch`, `hover`).
    pub fn evaluate_in(&self, expression: &str, frame: Option<i64>, context: &str) -> Request<Variable> {
        let expression = expression.to_owned();
        let context = context.to_owned();
        self.request(move |reply| Command::Evaluate { expression, frame, context, reply })
    }

    pub fn add_watch_expression(&self, name: &str) -> Request<String> {
        let name = name.to_owned();
        self.request(move |reply| Command::AddWatch { name, reply })
    }

    pub fn remove_watch_expression(&self, id: &str) -> Request<()> {
        let id = id.to_owned();
        self.request(move |reply| Command::RemoveWatch { id, reply })
    }

    pub fn watch_expressions(&self) -> Request<Vec<WatchExpression>> {
        self.request(|reply| Command::WatchExpressions { reply })
    }

    pub fn evaluate_watches(&self, frame: i64) -> Request<Vec<WatchResult>> {
        self.request(|reply| Command::EvaluateWatches { frame, reply })
    }

    pub fn set_breakpoints(&self, file: &str, breakpoints: Vec<Breakpoint>) -> Request<Vec<Breakpoint>> {
        let file = file.to_owned();
        self.request(move |reply| Command::SetBreakpoints { file, breakpoints, reply })
    }

    pub fn add_breakpoint(&self, breakpoint: Breakpoint) -> Request<Breakpoint> {
        self.request(move |reply| Command::AddBreakpoint { breakpoint, reply })
    }

    pub fn remove_breakpoint(&self, id: &str) -> Request<()> {
        let id = id.to_owned();
        self.request(move |reply| Command::RemoveBreakpoint { id, reply })
    }

    pub fn set_breakpoint_enabled(&self, id: &str, enabled: bool) -> Request<()> {
        let id = id.to_owned();
        self.request(move |reply| Command::SetBreakpointEnabled { id, enabled, reply })
    }

    pub fn breakpoints(&self) -> Request<Vec<Breakpoint>> {
        self.request(|reply| Command::Breakpoints { reply })
    }

    pub fn exception_filters(&self) -> Request<Vec<ExceptionFilter>> {
        self.request(|reply| Command::ExceptionFilters { reply })
    }

    pub fn set_exception_filter(&self, filter: &str, enabled: bool) -> Request<()> {
        let filter = filter.to_owned();
        self.request(move |reply| Command::SetExceptionFilter { filter, enabled, reply })
    }

    /// Registers where an adapter's main JS lives, e.g. `("js-debug", path)`. The installer
    /// may call this any time it finds an adapter; the next start uses it.
    pub fn set_adapter_main(&self, adapter: &str, path: impl Into<PathBuf>) -> Request<()> {
        let adapter = adapter.to_owned();
        let path = path.into();
        self.request(move |reply| Command::SetAdapterMain { adapter, path, reply })
    }

    pub fn resolve_adapter(&self, config: Value) -> Request<AdapterCommand> {
        self.request(move |reply| Command::ResolveAdapter { config, reply })
    }
}

impl Drop for DebugService {
    fn drop(&mut self) {
        let _ = self.commands.send(Input::Command(Command::Shutdown));
    }
}
