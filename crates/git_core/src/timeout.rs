//! Runs a git child process and kills it when it takes too long.

use std::ffi::OsString;
use std::io::Read;
use std::process::{Child, Command, Output, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const NETWORK_LIMIT: Duration = Duration::from_secs(120);
pub const LOCAL_LIMIT: Duration = Duration::from_secs(30);

const POLL_STEP: Duration = Duration::from_millis(25);
const NETWORK_COMMANDS: [&str; 4] = ["fetch", "pull", "push", "clone"];

/// Network commands get the long limit, everything else the short one.
pub fn limit_for(args: &[OsString]) -> Duration {
    let is_network = args.iter().filter_map(|arg| arg.to_str()).find(|arg| !arg.starts_with('-')).is_some_and(|name| NETWORK_COMMANDS.contains(&name));
    if is_network { NETWORK_LIMIT } else { LOCAL_LIMIT }
}

fn drain_pipe<Pipe: Read + Send + 'static>(pipe: Option<Pipe>) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

fn stop_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub fn output_within(mut command: Command, limit: Duration) -> Result<Output, String> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| format!("could not start git: {error}"))?;
    let stdout_reader = drain_pipe(child.stdout.take());
    let stderr_reader = drain_pipe(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= limit => {
                stop_child(&mut child);
                return Err(format!("git took longer than {} s and was stopped", limit.as_secs()));
            }
            Ok(None) => thread::sleep(POLL_STEP),
            Err(error) => {
                stop_child(&mut child);
                return Err(format!("could not wait for git: {error}"));
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    Ok(Output { status, stdout, stderr })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn network_commands_get_the_long_limit() {
        let args: Vec<OsString> = ["--no-optional-locks", "fetch", "--prune"].iter().map(OsString::from).collect();
        assert_eq!(limit_for(&args), NETWORK_LIMIT);
    }

    #[::core::prelude::v1::test]
    fn local_commands_get_the_short_limit() {
        let args: Vec<OsString> = ["status", "--porcelain=v2"].iter().map(OsString::from).collect();
        assert_eq!(limit_for(&args), LOCAL_LIMIT);
    }
}
