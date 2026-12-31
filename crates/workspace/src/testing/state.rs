//! Testing view state: discovery, test runs, live events and node state updates.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui_kit::*;
use test_runner::{RunTarget, TestEvent, TestNode, TestState};

use super::output::OutputLog;
use crate::MiraiWindow;

/// Streamed events are flushed to the UI at most this often.
const FLUSH_EVERY: Duration = Duration::from_millis(100);
/// Hard cap on one flushed batch, so a flood of output stays bounded in memory.
const MAX_BATCH_EVENTS: usize = 8_192;

pub(crate) struct TestingState {
    pub(crate) project_root: String,
    pub(crate) nodes: Vec<TestNode>,
    pub(crate) problems: Vec<String>,
    pub(crate) discovering: bool,
    pub(crate) running: bool,
    pub(crate) output: OutputLog,
    /// Suite and file nodes the user folded.
    pub(crate) collapsed: HashSet<String>,
    /// Failed tests whose message block the user folded.
    pub(crate) collapsed_failures: HashSet<String>,
    pub(crate) scroll: ScrollHandle,
    pub(crate) output_scroll: UniformListScrollHandle,
    run_handle: Option<test_runner::RunHandle>,
    /// Bumped on every discovery, so stale discovery results are dropped.
    generation: u64,
    /// Bumped on every run start and stop, so stale run events are dropped.
    run_id: u64,
    discover_task: Option<Task<()>>,
    run_task: Option<Task<()>>,
}

impl Default for TestingState {
    fn default() -> Self {
        Self {
            project_root: String::new(),
            nodes: Vec::new(),
            problems: Vec::new(),
            discovering: false,
            running: false,
            output: OutputLog::default(),
            collapsed: HashSet::new(),
            collapsed_failures: HashSet::new(),
            scroll: ScrollHandle::new(),
            output_scroll: UniformListScrollHandle::new(),
            run_handle: None,
            generation: 0,
            run_id: 0,
            discover_task: None,
            run_task: None,
        }
    }
}

impl TestingState {
    pub(crate) fn toggle_collapsed(&mut self, id: &str) {
        toggle_membership(&mut self.collapsed, id);
    }

    pub(crate) fn toggle_failure(&mut self, id: &str) {
        toggle_membership(&mut self.collapsed_failures, id);
    }

    fn stop(&mut self) -> bool {
        if !self.running {
            return false;
        }
        self.run_id += 1;
        if let Some(handle) = self.run_handle.take() {
            handle.cancel();
        }
        self.running = false;
        mark_running_idle(&mut self.nodes);
        self.output.push_line("* The test run was stopped.");
        true
    }

    fn reset_for(&mut self, root: &str) {
        self.stop();
        self.project_root = root.to_string();
        self.nodes.clear();
        self.problems.clear();
        self.discovering = false;
        self.collapsed.clear();
        self.collapsed_failures.clear();
        self.output = OutputLog::default();
        self.generation += 1;
        self.discover_task = None;
        self.run_task = None;
    }

    fn apply_events(&mut self, events: Vec<TestEvent>) {
        for event in events {
            match event {
                TestEvent::TestStarted { id } => {
                    visit_node_mut(&mut self.nodes, &id, &mut |node| {
                        node.state = TestState::Running;
                        node.duration_ms = None;
                        node.output.clear();
                        node.failure = None;
                    });
                }
                TestEvent::TestFinished(outcome) => {
                    let id = outcome.id.clone();
                    let mut pending = Some(outcome);
                    visit_node_mut(&mut self.nodes, &id, &mut |node| {
                        if let Some(outcome) = pending.take() {
                            node.state = outcome.state;
                            node.duration_ms = outcome.duration_ms;
                            node.output = outcome.output;
                            node.failure = outcome.failure;
                        }
                    });
                }
                TestEvent::Output(line) => self.output.push_line(&line),
                TestEvent::RunFinished(summary) => {
                    self.running = false;
                    self.run_handle = None;
                    if summary.cancelled {
                        self.output.push_line("* The test run was cancelled.");
                    }
                }
            }
        }
        settle_parents(&mut self.nodes);
    }
}

fn toggle_membership(set: &mut HashSet<String>, id: &str) {
    if !set.remove(id) {
        set.insert(id.to_string());
    }
}

fn visit_node_mut<F: FnMut(&mut TestNode)>(nodes: &mut [TestNode], id: &str, apply: &mut F) -> bool {
    for node in nodes {
        if node.id == id {
            apply(node);
            return true;
        }
        if visit_node_mut(&mut node.children, id, &mut *apply) {
            return true;
        }
    }
    false
}

/// Suite and file rows take their state from their children.
fn settle_parents(nodes: &mut [TestNode]) {
    for node in nodes {
        settle_parents(&mut node.children);
        if node.children.is_empty() {
            continue;
        }
        let (mut running, mut failed, mut not_run, mut passed) = (false, false, false, false);
        for child in &node.children {
            match child.state {
                TestState::Running => running = true,
                TestState::Failed => failed = true,
                TestState::NotRun => not_run = true,
                TestState::Passed => passed = true,
                TestState::Skipped => {}
            }
        }
        node.state = if running {
            TestState::Running
        } else if failed {
            TestState::Failed
        } else if not_run {
            TestState::NotRun
        } else if passed {
            TestState::Passed
        } else {
            TestState::Skipped
        };
    }
}

fn mark_running_idle(nodes: &mut [TestNode]) {
    for node in nodes {
        if node.state == TestState::Running {
            node.state = TestState::NotRun;
        }
        mark_running_idle(&mut node.children);
    }
}

fn reset_subtree(node: &mut TestNode) {
    node.state = TestState::NotRun;
    node.duration_ms = None;
    node.output.clear();
    node.failure = None;
    for child in &mut node.children {
        reset_subtree(child);
    }
}

fn reset_for_target(nodes: &mut [TestNode], target: &RunTarget) {
    match target {
        RunTarget::All => {
            for node in nodes {
                reset_subtree(node);
            }
        }
        RunTarget::Test(id) => {
            visit_node_mut(nodes, id, &mut reset_subtree);
        }
        RunTarget::File(file) => reset_file(nodes, file),
    }
}

fn reset_file(nodes: &mut [TestNode], file: &str) {
    for node in nodes {
        if node.file == file {
            reset_subtree(node);
        } else {
            reset_file(&mut node.children, file);
        }
    }
}

/// Background thread: reads the runner's std channel and forwards batches over the async channel,
/// flushing at most once every [`FLUSH_EVERY`].
fn forward_events(events: Receiver<TestEvent>, batches: UnboundedSender<Vec<TestEvent>>) {
    let mut pending: Vec<TestEvent> = Vec::new();
    loop {
        let deadline = Instant::now() + FLUSH_EVERY;
        let mut disconnected = false;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || pending.len() >= MAX_BATCH_EVENTS {
                break;
            }
            match events.recv_timeout(remaining) {
                Ok(event) => pending.push(event),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if !pending.is_empty() && batches.unbounded_send(std::mem::take(&mut pending)).is_err() {
            return;
        }
        if disconnected {
            return;
        }
    }
}

impl MiraiWindow {
    /// Discovers the project's tests the first time the Testing view opens for it.
    pub(crate) fn ensure_testing_discovered(&mut self, cx: &mut Context<Self>) {
        if self.testing.project_root == self.project_root {
            return;
        }
        self.testing.reset_for(&self.project_root);
        self.start_discover(false, cx);
    }

    pub(crate) fn refresh_tests(&mut self, cx: &mut Context<Self>) {
        if self.testing.running {
            return;
        }
        self.ext_host.read(cx).refresh_extension_tests();
        self.start_discover(true, cx);
    }

    pub(crate) fn stop_tests(&mut self, cx: &mut Context<Self>) {
        self.stop_extension_tests(cx);
        if self.testing.stop() {
            cx.notify();
        }
    }

    fn start_discover(&mut self, fresh: bool, cx: &mut Context<Self>) {
        let root = PathBuf::from(&self.project_root);
        self.testing.generation += 1;
        let generation = self.testing.generation;
        self.testing.discovering = true;
        cx.notify();
        self.testing.discover_task = Some(cx.spawn(async move |this, cx| {
            let discovery = cx
                .background_executor()
                .spawn(async move {
                    if fresh {
                        test_runner::discover_fresh(&root)
                    } else {
                        test_runner::discover(&root)
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.testing.generation != generation {
                    return;
                }
                this.testing.discovering = false;
                this.testing.nodes = discovery.nodes;
                this.testing.problems = discovery.problems;
                this.testing.collapsed_failures.clear();
                this.remerge_extension_tests(cx);
                this.refresh_test_marks(cx);
                cx.notify();
            });
        }));
    }

    pub(crate) fn start_run(&mut self, target: RunTarget, cx: &mut Context<Self>) {
        if self.run_extension_tests_for(&target, cx) {
            return;
        }
        if self.testing.running {
            return;
        }
        let root = PathBuf::from(&self.project_root);
        self.testing.run_id += 1;
        let run_id = self.testing.run_id;
        self.testing.running = true;
        self.testing.output.clear();
        self.testing.collapsed_failures.clear();
        reset_for_target(&mut self.testing.nodes, &target);
        cx.notify();

        let (std_tx, std_rx) = std::sync::mpsc::channel::<TestEvent>();
        let (batch_tx, mut batch_rx) = futures::channel::mpsc::unbounded::<Vec<TestEvent>>();
        std::thread::spawn(move || forward_events(std_rx, batch_tx));

        self.testing.run_task = Some(cx.spawn(async move |this, cx| {
            let handle = cx
                .background_executor()
                .spawn(async move { test_runner::run(&root, target, std_tx) })
                .await;
            let mut pending_handle = Some(handle);
            let kept = this.update(cx, |this, cx| {
                if this.testing.run_id != run_id {
                    return false;
                }
                this.testing.run_handle = pending_handle.take();
                cx.notify();
                true
            });
            if !matches!(kept, Ok(true)) {
                if let Some(handle) = pending_handle.take() {
                    handle.cancel();
                }
                return;
            }
            while let Some(batch) = batch_rx.next().await {
                let alive = this.update(cx, |this, cx| {
                    if this.testing.run_id != run_id {
                        return false;
                    }
                    this.testing.apply_events(batch);
                    this.refresh_test_marks(cx);
                    cx.notify();
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
    }
}
