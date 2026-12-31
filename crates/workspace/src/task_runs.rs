//! Running the project's `.vscode/tasks.json` tasks ("Run task…", "Run build task" on Ctrl+Shift+B): the
//! output goes to the Problems panel's Output view, and what the task's problem matchers find goes to its list.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use editor_pane::{FileProblems, Problem, ProblemSeverity};
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use vscode_tasks::configuration::Task as TaskConfig;
use vscode_tasks::run::{self as runner, OutputLog, OutputWatcher, RunEvent, RunningTask, TaskProblems, Variables};

use crate::MiraiWindow;
use crate::keymap::{RunBuildTask, RunTask, StopTask};

const LOG_LINES: usize = 5_000;
const BATCH: usize = 512;

/// Where the last run stands, for the panel's header.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RunState {
    Running(String),
    Finished { label: String, code: Option<i32> },
    Failed { label: String, reason: String },
    Stopped(String),
}

impl RunState {
    pub(crate) fn text(&self) -> String {
        match self {
            RunState::Running(label) => format!("Running {label}…"),
            RunState::Finished { label, code: Some(0) } => format!("{label} finished"),
            RunState::Finished { label, code: Some(code) } => format!("{label} failed (exit code {code})"),
            RunState::Finished { label, code: None } => format!("{label} ended"),
            RunState::Failed { label, reason } => format!("{label} couldn't run: {reason}"),
            RunState::Stopped(label) => format!("{label} stopped"),
        }
    }

    pub(crate) fn is_running(&self) -> bool {
        matches!(self, RunState::Running(_))
    }
}

/// The task runs of one window.
#[derive(Default)]
pub(crate) struct TaskRuns {
    pub(crate) problems: TaskProblems,
    pub(crate) log: Option<OutputLog>,
    pub(crate) state: Option<RunState>,
    /// The Problems panel shows the task output instead of the problem list.
    pub(crate) show_output: bool,
    processes: Vec<Arc<Mutex<RunningTask>>>,
    generation: u64,
    _run: Option<Task<()>>,
}

impl TaskRuns {
    fn stop_all(&mut self) {
        for process in self.processes.drain(..) {
            if let Ok(mut process) = process.lock() {
                process.stop();
            }
        }
    }

    pub(crate) fn log_lines(&self) -> Vec<String> {
        self.log.as_ref().map(OutputLog::lines).unwrap_or_default()
    }

    /// The task problems the way the Problems panel lists them.
    pub(crate) fn file_problems(&self) -> Vec<FileProblems> {
        self.problems
            .files()
            .into_iter()
            .map(|(path, problems)| FileProblems {
                path,
                problems: problems
                    .into_iter()
                    .map(|problem| Problem {
                        line: problem.line,
                        column: problem.column,
                        severity: severity_of(&problem),
                        message: match (&problem.source, &problem.code) {
                            (Some(source), Some(code)) => format!("{} ({source} {code})", problem.message),
                            (Some(source), None) => format!("{} ({source})", problem.message),
                            (None, Some(code)) => format!("{} ({code})", problem.message),
                            (None, None) => problem.message,
                        },
                    })
                    .collect(),
            })
            .collect()
    }
}

fn severity_of(problem: &runner::TaskProblem) -> ProblemSeverity {
    if problem.is_error() {
        ProblemSeverity::Error
    } else if problem.is_warning() {
        ProblemSeverity::Warning
    } else {
        ProblemSeverity::Info
    }
}

/// The editor's problems with the task problems added, files sorted by path.
pub(crate) fn merged_problems(mut editor: Vec<FileProblems>, tasks: Vec<FileProblems>) -> Vec<FileProblems> {
    for file in tasks {
        match editor.iter_mut().find(|known| same_file(&known.path, &file.path)) {
            Some(known) => {
                for problem in file.problems {
                    if !known.problems.contains(&problem) {
                        known.problems.push(problem);
                    }
                }
            }
            None => editor.push(file),
        }
    }
    editor
}

fn same_file(a: &Path, b: &Path) -> bool {
    let text = |path: &Path| path.to_string_lossy().replace('\\', "/").to_lowercase();
    if cfg!(windows) { text(a) == text(b) } else { a == b }
}

/// Waits for the process to end without holding its lock for long, so Stop never waits on this.
fn wait_for_exit(process: &Mutex<RunningTask>) -> Option<i32> {
    loop {
        match process.lock() {
            Ok(mut process) => {
                if let Some(code) = process.try_exit_code() {
                    return code;
                }
            }
            Err(_) => return None,
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits a little for output, then takes what else is ready, so one update carries many lines.
fn next_batch(events: Receiver<RunEvent>) -> (Receiver<RunEvent>, Vec<RunEvent>, bool) {
    let mut batch = Vec::new();
    match events.recv_timeout(Duration::from_millis(150)) {
        Ok(event) => batch.push(event),
        Err(RecvTimeoutError::Timeout) => return (events, batch, false),
        Err(RecvTimeoutError::Disconnected) => return (events, batch, true),
    }
    while batch.len() < BATCH {
        match events.try_recv() {
            Ok(event) => batch.push(event),
            Err(_) => break,
        }
    }
    (events, batch, false)
}

/// Feeds a batch of output to the log and the matchers; None once the run is replaced or the window is gone,
/// else (output closed, a background cycle ended).
fn feed_batch(this: &WeakEntity<MiraiWindow>, generation: u64, watcher: &mut OutputWatcher, batch: Vec<RunEvent>, cx: &mut AsyncApp) -> Option<(bool, bool)> {
    let updated = this.update(cx, |this, cx| {
        let runs = &mut this.task_runs;
        if runs.generation != generation {
            return None;
        }
        let (mut closed, mut cycle_done) = (false, false);
        for event in batch {
            match event {
                RunEvent::Output(text) => {
                    if let Some(log) = runs.log.as_mut() {
                        log.push(&text);
                    }
                    cycle_done |= watcher.feed(&text, &mut runs.problems);
                }
                RunEvent::OutputClosed => closed = true,
            }
        }
        cx.notify();
        Some((closed, cycle_done))
    });
    updated.ok().flatten()
}

impl MiraiWindow {
    pub(crate) fn on_run_task(&mut self, _: &RunTask, window: &mut Window, cx: &mut Context<Self>) {
        self.open_task_picker(window, cx);
    }

    pub(crate) fn on_run_build_task(&mut self, _: &RunBuildTask, window: &mut Window, cx: &mut Context<Self>) {
        let (tasks, problems) = runner::load_tasks(Path::new(&self.project_root));
        match runner::default_build_task(&tasks) {
            Some(task) => {
                let label = task.label.clone();
                self.run_task_labelled(&label, window, cx);
            }
            None if tasks.is_empty() => window.push_notification(problems.first().cloned().unwrap_or_else(|| "This project has no tasks in .vscode/tasks.json".to_string()), cx),
            // No default build task: let the user pick, as VS Code does.
            None => self.open_task_picker(window, cx),
        }
    }

    pub(crate) fn on_stop_task(&mut self, _: &StopTask, _: &mut Window, cx: &mut Context<Self>) {
        self.stop_task(cx);
    }

    pub(crate) fn stop_task(&mut self, cx: &mut Context<Self>) {
        let runs = &mut self.task_runs;
        runs.generation += 1;
        runs.stop_all();
        runs._run = None;
        if let Some(RunState::Running(label)) = runs.state.clone() {
            runs.state = Some(RunState::Stopped(label));
            if let Some(log) = runs.log.as_mut() {
                log.push_line("* The task was stopped.");
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_task_output(&mut self, cx: &mut Context<Self>) {
        self.task_runs.show_output = !self.task_runs.show_output;
        cx.notify();
    }

    /// Runs the task with this label and the tasks it depends on, one after another. Tasks extensions provide are
    /// found too, and a tasks.json entry that configures one (`"type": "npm"`) runs that task with its settings.
    pub(crate) fn run_task_labelled(&mut self, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        let folder = PathBuf::from(&self.project_root);
        let (configured, problems) = runner::load_tasks(&folder);
        let provided = crate::extension_tasks::provided();
        let mut tasks: Vec<TaskConfig> = configured.iter().map(|task| crate::extension_tasks::resolved(task, &provided)).collect();
        let more: Vec<TaskConfig> = provided.iter().filter(|task| !tasks.iter().any(|known| known.label == task.label)).cloned().collect();
        tasks.extend(more);
        let Some(task) = tasks.iter().find(|task| task.label == label) else {
            window.push_notification(problems.first().cloned().unwrap_or_else(|| format!("No task named \"{label}\" in .vscode/tasks.json")), cx);
            return;
        };
        let plan: Vec<TaskConfig> = match runner::plan(task, &tasks) {
            Ok(plan) => plan.into_iter().cloned().collect(),
            Err(reason) => {
                window.push_notification(reason, cx);
                return;
            }
        };
        self.run_task_plan(label.to_string(), plan, window, cx);
    }

    /// Runs `plan` in order, as the run called `label`. Extensions hear when each task starts and ends.
    pub(crate) fn run_task_plan(&mut self, label: String, plan: Vec<TaskConfig>, window: &mut Window, cx: &mut Context<Self>) {
        let folder = PathBuf::from(&self.project_root);
        let file = self.editor_pane.read(cx).active_file_path().map(Path::to_path_buf);
        let variables = Variables { workspace_folder: folder, file };
        if let [only] = plan.as_slice()
            && runner::command_for(only, &variables).is_none()
        {
            self.explain_unrunnable_task(only, window, cx);
            return;
        }
        self.stop_task(cx);
        let runs = &mut self.task_runs;
        let generation = runs.generation;
        runs.state = Some(RunState::Running(label.clone()));
        runs.log = Some(OutputLog::new(LOG_LINES));
        runs.show_output = true;
        self.set_problems_open(true, cx);
        self.task_runs._run = Some(cx.spawn(async move |this, cx| {
            let registry = runner::registry();
            let last = plan.len().saturating_sub(1);
            let mut code = None;
            for (index, task) in plan.iter().enumerate() {
                let Some(spec) = runner::command_for(task, &variables) else { continue };
                let (matchers, matcher_problems) = runner::matchers_for(task, &registry, &variables);
                let started = this.update(cx, |this, cx| {
                    let runs = &mut this.task_runs;
                    if runs.generation != generation {
                        return None;
                    }
                    let log = runs.log.get_or_insert_with(|| OutputLog::new(LOG_LINES));
                    for problem in &matcher_problems {
                        log.push_line(&format!("* {problem}"));
                    }
                    log.push_line(&format!("> Executing task: {} <", spec.display));
                    log.push_line("");
                    cx.notify();
                    match RunningTask::start(&spec) {
                        Ok((process, events)) => {
                            let process_id = process.id();
                            let process = Arc::new(Mutex::new(process));
                            runs.processes.push(process.clone());
                            let watcher = OutputWatcher::new(matchers, &runs.problems);
                            this.report_task_started(task, process_id, cx);
                            Some(Ok((process, events, watcher)))
                        }
                        Err(error) => Some(Err(format!("{}: {error}", spec.program))),
                    }
                });
                let (process, mut events, mut watcher) = match started {
                    Ok(Some(Ok(started))) => started,
                    Ok(Some(Err(reason))) => {
                        let _ = this.update(cx, |this, cx| {
                            this.task_runs.state = Some(RunState::Failed { label: task.label.clone(), reason });
                            cx.notify();
                        });
                        return;
                    }
                    _ => return,
                };
                // A background task that a later task depends on only has to finish its first cycle; its output
                // keeps feeding the problems while the next task runs.
                let wait_for_cycle = task.is_background && index < last;
                let closed = loop {
                    let (back, batch, disconnected) = cx.background_executor().spawn(async move { next_batch(events) }).await;
                    events = back;
                    let Some((ended, cycle_done)) = feed_batch(&this, generation, &mut watcher, batch, cx) else { return };
                    let closed = ended || disconnected;
                    if closed || (wait_for_cycle && cycle_done) {
                        break closed;
                    }
                };
                if wait_for_cycle && !closed {
                    let this = this.clone();
                    cx.spawn(async move |cx| {
                        loop {
                            let (back, batch, disconnected) = cx.background_executor().spawn(async move { next_batch(events) }).await;
                            events = back;
                            let Some((ended, _)) = feed_batch(&this, generation, &mut watcher, batch, cx) else { return };
                            if ended || disconnected {
                                let _ = this.update(cx, |this, cx| {
                                    if this.task_runs.generation == generation {
                                        watcher.finish(&mut this.task_runs.problems);
                                        cx.notify();
                                    }
                                });
                                return;
                            }
                        }
                    })
                    .detach();
                    continue;
                }
                let exit = cx
                    .background_executor()
                    .spawn({
                        let process = process.clone();
                        async move { wait_for_exit(&process) }
                    })
                    .await;
                code = exit;
                let keep_going = this.update(cx, |this, cx| {
                    let runs = &mut this.task_runs;
                    if runs.generation != generation {
                        return false;
                    }
                    watcher.finish(&mut runs.problems);
                    runs.processes.retain(|running| !Arc::ptr_eq(running, &process));
                    if let Some(log) = runs.log.as_mut() {
                        log.push_line("");
                        log.push_line(&match exit {
                            Some(code) => format!("* The task \"{}\" ended with exit code {code}.", task.label),
                            None => format!("* The task \"{}\" ended.", task.label),
                        });
                    }
                    this.report_task_ended(task, exit, cx);
                    cx.notify();
                    exit.is_none_or(|code| code == 0) || index == last
                });
                if !matches!(keep_going, Ok(true)) {
                    let _ = this.update(cx, |this, cx| {
                        if this.task_runs.generation == generation {
                            this.task_runs.state = Some(RunState::Finished { label: task.label.clone(), code: exit });
                            cx.notify();
                        }
                    });
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                let runs = &mut this.task_runs;
                if runs.generation == generation {
                    runs.state = Some(RunState::Finished { label, code });
                    // Errors found: show them rather than the output.
                    if runs.problems.counts().0 > 0 {
                        runs.show_output = false;
                    }
                    cx.notify();
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(line: u32, message: &str) -> Problem {
        Problem { line, column: 0, severity: ProblemSeverity::Error, message: message.to_string() }
    }

    #[::core::prelude::v1::test]
    fn task_problems_join_the_editors_file_by_file() {
        let editor = vec![FileProblems { path: PathBuf::from("/p/a.rs"), problems: vec![problem(1, "x")] }];
        let tasks = vec![
            FileProblems { path: PathBuf::from("/p/a.rs"), problems: vec![problem(1, "x"), problem(2, "y")] },
            FileProblems { path: PathBuf::from("/p/b.rs"), problems: vec![problem(0, "z")] },
        ];
        let merged = merged_problems(editor, tasks);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].problems.len(), 2);
        assert_eq!(merged[1].path, PathBuf::from("/p/b.rs"));
    }

    #[::core::prelude::v1::test]
    fn the_state_reads_plainly() {
        assert_eq!(RunState::Running("build".into()).text(), "Running build…");
        assert_eq!(RunState::Finished { label: "build".into(), code: Some(0) }.text(), "build finished");
        assert_eq!(RunState::Finished { label: "build".into(), code: Some(101) }.text(), "build failed (exit code 101)");
    }
}
