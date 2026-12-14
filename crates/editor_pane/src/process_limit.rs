//! Runs a child process with a time limit: a hung formatter is killed instead of blocking save forever.

use std::io::{Read, Write as _};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A formatter that takes longer than this is killed.
pub const FORMATTER_LIMIT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const PIPE_DRAIN_WAIT: Duration = Duration::from_secs(2);

fn read_all_in_thread<Pipe: Read + Send + 'static>(pipe: Option<Pipe>) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    receiver
}

/// Output of `command` fed `input`. Err("timed out after N s") when it runs past `limit` (the process is killed).
pub fn run_limited(mut command: Command, input: Option<Vec<u8>>, limit: Duration) -> Result<Output, String> {
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    if let (Some(mut stdin), Some(bytes)) = (child.stdin.take(), input) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    let stdout = read_all_in_thread(child.stdout.take());
    let stderr = read_all_in_thread(child.stderr.take());
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("timed out after {} s", limit.as_secs_f32()));
            }
            Ok(None) => std::thread::sleep(POLL_INTERVAL),
            Err(error) => return Err(error.to_string()),
        }
    };
    Ok(Output { status, stdout: stdout.recv_timeout(PIPE_DRAIN_WAIT).unwrap_or_default(), stderr: stderr.recv_timeout(PIPE_DRAIN_WAIT).unwrap_or_default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    fn shell(script: &str) -> Command {
        let mut command = Command::new("cmd");
        command.args(["/C", script]);
        command
    }

    #[cfg(not(windows))]
    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[cfg(windows)]
    const SLOW: &str = "%SystemRoot%\\System32\\ping.exe -n 20 127.0.0.1 > nul";
    #[cfg(not(windows))]
    const SLOW: &str = "sleep 20";

    #[::core::prelude::v1::test]
    fn finished_process_returns_its_output() {
        let output = run_limited(shell("echo hello"), None, Duration::from_secs(10)).unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("hello"));
    }

    #[::core::prelude::v1::test]
    fn hung_process_is_killed_at_the_limit() {
        let started = Instant::now();
        let result = run_limited(shell(SLOW), None, Duration::from_millis(300));
        assert_eq!(result.unwrap_err(), "timed out after 0.3 s");
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
