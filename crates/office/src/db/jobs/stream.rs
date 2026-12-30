//! Helpers to stream data to and from mysql.exe / mysqldump.exe child processes.

use anyhow::Result;
use std::time::Duration;
use std::io::{Read, Write};
use std::process::{Child, ChildStderr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use super::filter::InsertFilter;
use super::progress::CANCELLED;
use crate::mysql::LocalClient;

pub const CHUNK_BYTES: usize = 256 * 1024;

/// Reads stderr on its own thread so a full pipe never blocks the process.
pub fn drain_stderr(stderr: Option<ChildStderr>) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stderr {
            let _ = stream.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

pub fn finish_client(child: &mut Child, stderr_thread: JoinHandle<String>) -> Result<()> {
    let status = child.wait()?;
    let stderr = stderr_thread.join().unwrap_or_default();
    anyhow::ensure!(status.success(), "mysql: {}", stderr.trim());
    Ok(())
}

pub fn kill_client(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub fn cancelled_error() -> anyhow::Error {
    anyhow::anyhow!(CANCELLED)
}

/// Copies `reader` (at most `limit` bytes) into the client's stdin; with a filter, only the kept lines.
/// `on_chunk` sees every chunk read, before filtering. Cancel kills the process.
pub(crate) fn pipe_into_client(
    client: &mut LocalClient,
    reader: impl Read,
    limit: Option<u64>,
    cancel: &AtomicBool,
    filter: Option<&mut InsertFilter>,
    on_chunk: impl FnMut(&[u8]),
) -> Result<()> {
    let stderr_thread = drain_stderr(client.child.stderr.take());
    let Some(stdin) = client.child.stdin.take() else {
        kill_client(&mut client.child);
        return Err(anyhow::anyhow!("client stdin"));
    };
    let process_id = client.child.id();
    let copy_done = AtomicBool::new(false);
    let copied = std::thread::scope(|scope| {
        scope.spawn(|| kill_when_cancelled(process_id, cancel, &copy_done));
        let copied = copy_into_stdin(stdin, reader, limit, cancel, filter, on_chunk);
        copy_done.store(true, Ordering::Relaxed);
        copied
    });
    let write_failed = match copied {
        Ok(write_failed) => write_failed,
        Err(error) => {
            kill_client(&mut client.child);
            return Err(error);
        }
    };
    if cancel.load(Ordering::Relaxed) {
        kill_client(&mut client.child);
        return Err(cancelled_error());
    }
    finish_client(&mut client.child, stderr_thread)?;
    anyhow::ensure!(!write_failed, "writing to mysql failed");
    Ok(())
}

/// Polls the cancel flag so Cancel works even while a write to the client blocks.
fn kill_when_cancelled(process_id: u32, cancel: &AtomicBool, copy_done: &AtomicBool) {
    while !copy_done.load(Ordering::Relaxed) {
        if cancel.load(Ordering::Relaxed) {
            kill_process_by_id(process_id);
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(windows)]
fn kill_process_by_id(process_id: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("taskkill").args(["/PID", &process_id.to_string(), "/F"]).creation_flags(CREATE_NO_WINDOW).output();
}

#[cfg(not(windows))]
fn kill_process_by_id(process_id: u32) {
    let _ = std::process::Command::new("kill").args(["-9", &process_id.to_string()]).output();
}

/// MariaDB dumps start with `/*!999999\- enable the sandbox mode */`, which MySQL's own client refuses.
fn without_sandbox_line(first_chunk: &[u8]) -> &[u8] {
    if !first_chunk.starts_with(b"/*!999999\\-") && !first_chunk.starts_with(b"/*M!999999\\-") {
        return first_chunk;
    }
    match first_chunk.iter().position(|byte| *byte == b'\n') {
        Some(line_end) => &first_chunk[line_end + 1..],
        None => first_chunk,
    }
}

/// Returns whether a write to the client failed.
fn copy_into_stdin(
    mut stdin: std::process::ChildStdin,
    mut reader: impl Read,
    limit: Option<u64>,
    cancel: &AtomicBool,
    mut filter: Option<&mut InsertFilter>,
    mut on_chunk: impl FnMut(&[u8]),
) -> Result<bool> {
    let mut buffer = vec![0u8; CHUNK_BYTES];
    let mut remaining = limit;
    let mut write_failed = false;
    let mut is_first_chunk = true;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled_error());
        }
        let wanted = match remaining {
            Some(0) => break,
            Some(left) => left.min(buffer.len() as u64) as usize,
            None => buffer.len(),
        };
        let read = reader.read(&mut buffer[..wanted])?;
        if read == 0 {
            break;
        }
        if let Some(left) = remaining.as_mut() {
            *left -= read as u64;
        }
        let chunk = &buffer[..read];
        on_chunk(chunk);
        let chunk = if std::mem::take(&mut is_first_chunk) { without_sandbox_line(chunk) } else { chunk };
        let written = match filter.as_deref_mut() {
            Some(line_filter) => stdin.write_all(&line_filter.feed(chunk)),
            None => stdin.write_all(chunk),
        };
        if written.is_err() {
            write_failed = true;
            break;
        }
    }
    if let Some(line_filter) = filter {
        let _ = stdin.write_all(&line_filter.finish());
    }
    drop(stdin);
    Ok(write_failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mariadb_sandbox_line_is_dropped() {
        assert_eq!(without_sandbox_line(b"/*!999999\\- enable the sandbox mode */ \nCREATE"), b"CREATE");
        assert_eq!(without_sandbox_line(b"/*M!999999\\- enable the sandbox mode */\nCREATE"), b"CREATE");
        assert_eq!(without_sandbox_line(b"-- MySQL dump 10.13\nCREATE"), b"-- MySQL dump 10.13\nCREATE");
    }
}
