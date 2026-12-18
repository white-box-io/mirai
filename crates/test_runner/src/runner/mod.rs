//! Run orchestration: one active run per project, streamed events, cancel via job object.

mod plan;
mod process;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use crate::job::RunJob;
use crate::model::{RunSummary, RunTarget, TestEvent, TestOutcome, TestState};
use crate::parsers::{self, ParserKind};

use process::ProcessResult;

/// Returned by [`run`]; call [`RunHandle::cancel`] to kill the whole process tree.
pub struct RunHandle {
    cancelled: Arc<AtomicBool>,
    job: Arc<RunJob>,
}

impl RunHandle {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.job.terminate();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

fn active_runs() -> &'static Mutex<HashSet<PathBuf>> {
    static ACTIVE: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashSet::new()))
}

fn project_key(root: &Path) -> PathBuf {
    fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

struct ActiveGuard {
    key: PathBuf,
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        let mut active = active_runs().lock().unwrap_or_else(|error| error.into_inner());
        active.remove(&self.key);
    }
}

/// Start a test run in the background and stream events over `events`.
/// Returns immediately; a second run for the same project is rejected with a message.
pub fn run(root: &Path, target: RunTarget, events: Sender<TestEvent>) -> RunHandle {
    let key = project_key(root);
    let inserted = {
        let mut active = active_runs().lock().unwrap_or_else(|error| error.into_inner());
        if active.contains(&key) {
            false
        } else {
            active.insert(key.clone());
            true
        }
    };
    if !inserted {
        let _ = events.send(TestEvent::Output(
            "a test run is already active for this project".to_string(),
        ));
        let _ = events.send(TestEvent::RunFinished(RunSummary {
            success: false,
            cancelled: false,
            exit_code: None,
        }));
        return RunHandle {
            cancelled: Arc::new(AtomicBool::new(true)),
            job: Arc::new(RunJob::new()),
        };
    }

    let cancelled = Arc::new(AtomicBool::new(false));
    let job = Arc::new(RunJob::new());
    let handle = RunHandle {
        cancelled: cancelled.clone(),
        job: job.clone(),
    };
    let root = root.to_path_buf();
    thread::spawn(move || {
        let _guard = ActiveGuard { key };
        execute(&root, &target, &events, &job, &cancelled);
    });
    handle
}

fn execute(
    root: &Path,
    target: &RunTarget,
    events: &Sender<TestEvent>,
    job: &Arc<RunJob>,
    cancelled: &Arc<AtomicBool>,
) {
    let specs = match plan::plan(root, target) {
        Ok(specs) => specs,
        Err(message) => {
            let _ = events.send(TestEvent::Output(message));
            let _ = events.send(TestEvent::RunFinished(RunSummary {
                success: false,
                cancelled: false,
                exit_code: None,
            }));
            return;
        }
    };

    let mut all_ok = true;
    let mut last_exit_code = None;
    let mut was_cancelled = false;
    for spec in &specs {
        if cancelled.load(Ordering::SeqCst) {
            was_cancelled = true;
            break;
        }
        let result = process::run_command(spec, root, job, cancelled, events);
        if !result.spawned {
            all_ok = false;
            last_exit_code = None;
            break;
        }
        let exit_code = result.exit_code;
        let result_cancelled = result.cancelled;
        let outcomes = parse_results(spec, root, &result);
        let failed = outcomes.iter().any(|outcome| outcome.state == TestState::Failed);
        emit_results(spec, events, result, outcomes);
        last_exit_code = exit_code;
        if result_cancelled || cancelled.load(Ordering::SeqCst) {
            was_cancelled = true;
            all_ok = false;
            break;
        }
        if exit_code != Some(0) || failed {
            all_ok = false;
        }
    }
    let cancelled_flag = was_cancelled || cancelled.load(Ordering::SeqCst);
    job.terminate();
    let _ = events.send(TestEvent::RunFinished(RunSummary {
        success: all_ok && !cancelled_flag,
        cancelled: cancelled_flag,
        exit_code: last_exit_code,
    }));
}

fn parse_results(spec: &plan::CommandSpec, root: &Path, result: &ProcessResult) -> Vec<TestOutcome> {
    match spec.parser {
        ParserKind::Libtest => parsers::libtest::parse(&result.combined, &spec.rust_targets),
        ParserKind::PhpUnitJunit => {
            let xml_text = spec
                .junit
                .as_ref()
                .and_then(|path| fs::read_to_string(path).ok())
                .unwrap_or_default();
            if let Some(path) = &spec.junit {
                let _ = fs::remove_file(path);
            }
            parsers::phpunit::parse_junit(root, &xml_text)
        }
        ParserKind::VitestJson => parsers::vitest::parse(root, &result.stdout),
        ParserKind::JestJson => parsers::jest::parse(root, &result.stdout),
    }
}

fn emit_results(
    spec: &plan::CommandSpec,
    events: &Sender<TestEvent>,
    result: ProcessResult,
    outcomes: Vec<TestOutcome>,
) {
    match spec.parser {
        ParserKind::Libtest => {
            for outcome in outcomes {
                if !result.live.has_started(&outcome.id) {
                    let _ = events.send(TestEvent::TestStarted { id: outcome.id.clone() });
                }
                if !result.live.is_finished(&outcome.id) {
                    let _ = events.send(TestEvent::TestFinished(outcome));
                }
            }
        }
        _ => {
            for outcome in outcomes {
                let _ = events.send(TestEvent::TestStarted {
                    id: outcome.id.clone(),
                });
                let _ = events.send(TestEvent::TestFinished(outcome));
            }
        }
    }
}
