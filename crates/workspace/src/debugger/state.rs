use std::{collections::{HashMap, VecDeque}, path::PathBuf, sync::Arc};
use gpui_kit::{AnyWindowHandle, Task};
use serde_json::Value;
use debug_service::{DebugService, breakpoints::{Breakpoint, ExceptionFilter}, Scope, WatchResult};
use vscode_debug::{session::{Thread, StackFrame, Variable}, model::WatchExpression};

#[derive(Clone, Debug, Default)]
pub(crate) enum DebuggerStatus {
    #[default] Idle,
    Installing(String), Starting, Running,
    Paused { thread: i64, file: Option<PathBuf>, line: Option<u32> },
    Error(String),
}

pub(crate) struct DebuggerState {
    pub(crate) project_root: String,
    pub(crate) service: Option<Arc<DebugService>>,
    pub(crate) launch_configs: Vec<Value>,
    pub(crate) selected_config: usize,
    pub(crate) configs_loaded: bool,
    pub(crate) status: DebuggerStatus,
    pub(crate) threads: Vec<Thread>,
    pub(crate) frames: Vec<StackFrame>,
    pub(crate) selected_frame: Option<i64>,
    pub(crate) scopes: Vec<Scope>,
    pub(crate) variables: HashMap<i64, Vec<Variable>>,
    pub(crate) watches: Vec<WatchExpression>,
    pub(crate) watch_results: Vec<WatchResult>,
    pub(crate) breakpoints: Vec<Breakpoint>,
    pub(crate) exception_filters: Vec<ExceptionFilter>,
    pub(crate) console: VecDeque<String>,
    pub(crate) event_task: Option<Task<()>>,
    /// This Mirai window, so a breakpoint hit shows here even when another app has focus.
    pub(crate) window: Option<AnyWindowHandle>,
    pub(crate) configs_loading: bool,
}

impl Default for DebuggerState {
    fn default() -> Self { Self { window: None, configs_loading: false, project_root: String::new(), service: None, launch_configs: vec![], selected_config: 0, configs_loaded: false, status: DebuggerStatus::Idle, threads: vec![], frames: vec![], selected_frame: None, scopes: vec![], variables: HashMap::new(), watches: vec![], watch_results: vec![], breakpoints: vec![], exception_filters: vec![], console: VecDeque::new(), event_task: None } }
}

impl DebuggerState {
    pub(crate) fn push_console(&mut self, line: String) { self.console.push_back(line); while self.console.len() > 5000 { self.console.pop_front(); } }

    pub(crate) fn clear_session(&mut self) {
        self.threads.clear();
        self.frames.clear();
        self.selected_frame = None;
        self.scopes.clear();
        self.variables.clear();
        self.watch_results.clear();
    }

    pub(crate) fn reset_for(&mut self, root: &str) {
        self.project_root = root.to_string();
        self.service = None;
        self.event_task = None;
        self.launch_configs.clear();
        self.selected_config = 0;
        self.configs_loaded = false;
        self.configs_loading = false;
        self.status = DebuggerStatus::Idle;
        self.watches.clear();
        self.breakpoints.clear();
        self.exception_filters.clear();
        self.console.clear();
        self.clear_session();
    }
}
