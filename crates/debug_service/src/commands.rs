//! Commands the public `DebugService` sends to its worker thread.

use std::path::PathBuf;

use serde_json::Value;
use vscode_debug::dap::AdapterCommand;
use vscode_debug::model::WatchExpression;
use vscode_debug::session::{StackFrame, Thread, Variable};

use crate::breakpoints::{Breakpoint, ExceptionFilter};
use crate::events::{Reply, Scope, WatchResult};

pub(crate) enum Command {
    Shutdown,
    Start { config: Value, reply: Reply<()> },
    Stop { reply: Reply<()> },
    Restart { config: Value, reply: Reply<()> },
    Continue { thread: i64, reply: Reply<()> },
    Pause { thread: i64, reply: Reply<()> },
    Step { kind: StepKind, thread: i64, reply: Reply<()> },
    Threads { reply: Reply<Vec<Thread>> },
    StackFrames { thread: i64, reply: Reply<Vec<StackFrame>> },
    Scopes { frame: i64, reply: Reply<Vec<Scope>> },
    Variables { reference: i64, reply: Reply<Vec<Variable>> },
    Evaluate { expression: String, frame: Option<i64>, context: String, reply: Reply<Variable> },
    AddWatch { name: String, reply: Reply<String> },
    RemoveWatch { id: String, reply: Reply<()> },
    WatchExpressions { reply: Reply<Vec<WatchExpression>> },
    EvaluateWatches { frame: i64, reply: Reply<Vec<WatchResult>> },
    SetBreakpoints { file: String, breakpoints: Vec<Breakpoint>, reply: Reply<Vec<Breakpoint>> },
    AddBreakpoint { breakpoint: Breakpoint, reply: Reply<Breakpoint> },
    RemoveBreakpoint { id: String, reply: Reply<()> },
    SetBreakpointEnabled { id: String, enabled: bool, reply: Reply<()> },
    Breakpoints { reply: Reply<Vec<Breakpoint>> },
    ExceptionFilters { reply: Reply<Vec<ExceptionFilter>> },
    SetExceptionFilter { filter: String, enabled: bool, reply: Reply<()> },
    SetAdapterMain { adapter: String, path: PathBuf, reply: Reply<()> },
    ResolveAdapter { config: Value, reply: Reply<AdapterCommand> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepKind {
    Over,
    In,
    Out,
}

impl StepKind {
    pub fn dap_command(self) -> &'static str {
        match self {
            StepKind::Over => "next",
            StepKind::In => "stepIn",
            StepKind::Out => "stepOut",
        }
    }
}
