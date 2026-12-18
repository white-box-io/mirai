//! Spawns one test command in the job object, streams output lines and live libtest events.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;

use crate::job::{RunJob, hide_window, set_low_priority};
use crate::model::TestEvent;
use crate::parsers::{LiveParser, ParserKind};

use super::plan::CommandSpec;

pub(crate) struct ProcessResult {
    pub stdout: String,
    /// stdout and stderr lines in arrival order (used for libtest target attribution).
    pub combined: String,
    pub exit_code: Option<i32>,
    pub cancelled: bool,
    pub spawned: bool,
    pub live: LiveParser,
}

pub(crate) fn run_command(
    spec: &CommandSpec,
    root: &Path,
    job: &Arc<RunJob>,
    cancelled: &Arc<AtomicBool>,
    events: &Sender<TestEvent>,
) -> ProcessResult {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in &spec.envs {
        command.env(key, value);
    }
    if spec.below_normal {
        set_low_priority(&mut command);
    } else {
        hide_window(&mut command);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = events.send(TestEvent::Output(format!(
                "failed to start {}: {error}",
                spec.program
            )));
            return ProcessResult {
                stdout: String::new(),
                combined: String::new(),
                exit_code: None,
                cancelled: cancelled.load(Ordering::SeqCst),
                spawned: false,
                live: LiveParser::new(spec.rust_targets.clone()),
            };
        }
    };
    job.attach(child.id());
    if cancelled.load(Ordering::SeqCst) {
        job.terminate();
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (line_tx, line_rx) = mpsc::channel::<(bool, String)>();
    let stdout_thread = stdout.map(|pipe| {
        let tx = line_tx.clone();
        thread::spawn(move || read_lines(pipe, true, tx))
    });
    let stderr_thread = stderr.map(|pipe| {
        let tx = line_tx.clone();
        thread::spawn(move || read_lines(pipe, false, tx))
    });
    drop(line_tx);

    let mut stdout_buf = String::new();
    let mut combined_buf = String::new();
    let mut live = LiveParser::new(spec.rust_targets.clone());
    let stream_live = spec.parser == ParserKind::Libtest;
    while let Ok((is_stdout, line)) = line_rx.recv() {
        combined_buf.push_str(&line);
        combined_buf.push('\n');
        if is_stdout {
            stdout_buf.push_str(&line);
            stdout_buf.push('\n');
        }
        let _ = events.send(TestEvent::Output(line.clone()));
        if stream_live {
            for event in live.feed_line(&line) {
                let _ = events.send(event);
            }
        }
    }
    if let Some(handle) = stdout_thread {
        let _ = handle.join();
    }
    if let Some(handle) = stderr_thread {
        let _ = handle.join();
    }
    let exit_code = child.wait().ok().and_then(|status| status.code());
    ProcessResult {
        stdout: stdout_buf,
        combined: combined_buf,
        exit_code,
        cancelled: cancelled.load(Ordering::SeqCst),
        spawned: true,
        live,
    }
}

fn read_lines<R: Read>(reader: R, is_stdout: bool, tx: Sender<(bool, String)>) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                while matches!(buf.last(), Some(b'\n' | b'\r')) {
                    buf.pop();
                }
                let line = String::from_utf8_lossy(&buf).into_owned();
                if tx.send((is_stdout, line)).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}
