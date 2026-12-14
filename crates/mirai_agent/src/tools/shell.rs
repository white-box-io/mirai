use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::process::Command;

use super::context::{ToolContext, ToolOutput};
use super::paths::{cut_to_char_boundary, required_string};
use crate::provider::{CancelSignal, ToolSpec};

const TIMEOUT: Duration = Duration::from_secs(300);
const MAX_OUTPUT_BYTES: usize = 30 * 1024;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "shell".into(),
        description: "Run a shell command (Git Bash on Windows) in the working folder. Times out after 300 seconds.".into(),
        parameters_schema: json!({
            "type": "object",
            "properties": {"command": {"type": "string"}},
            "required": ["command"]
        }),
    }
}

pub async fn run(args: Value, ctx: &ToolContext) -> ToolOutput {
    let command = match required_string(&args, "command") {
        Ok(command) => command,
        Err(output) => return output,
    };
    let child = match spawn_shell(&command, &ctx.cwd) {
        Ok(child) => child,
        Err(error) => return ToolOutput::error(format!("cannot start shell: {error}")),
    };
    let mut cancel = ctx.cancel.clone();
    let process_id = child.id();
    tokio::select! {
        finished = child.wait_with_output() => match finished {
            Ok(output) => describe_output(&command, &output),
            Err(error) => ToolOutput::error(format!("shell failed: {error}")),
        },
        _ = tokio::time::sleep(TIMEOUT) => {
            kill_process_tree(process_id);
            ToolOutput::error("command timed out after 300 seconds and was killed")
        }
        _ = wait_until_cancelled(&mut cancel) => {
            kill_process_tree(process_id);
            ToolOutput::error("command cancelled and killed")
        }
    }
}

#[cfg(windows)]
fn kill_process_tree(process_id: Option<u32>) {
    use std::os::windows::process::CommandExt;
    let Some(process_id) = process_id else { return };
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &process_id.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(not(windows))]
fn kill_process_tree(_process_id: Option<u32>) {}

async fn wait_until_cancelled(cancel: &mut CancelSignal) {
    loop {
        if *cancel.borrow() {
            return;
        }
        if cancel.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

fn spawn_shell(command: &str, cwd: &Path) -> std::io::Result<tokio::process::Child> {
    let mut shell = match find_bash() {
        Some(bash) => {
            let mut shell = Command::new(bash);
            shell.args(["-c", command]);
            shell
        }
        None => {
            let mut shell = Command::new("cmd");
            shell.args(["/C", command]);
            shell
        }
    };
    shell
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    shell.creation_flags(CREATE_NO_WINDOW);
    shell.spawn()
}

fn describe_output(command: &str, output: &Output) -> ToolOutput {
    let exit_code = output.status.code();
    let combined = combined_text(output);
    let compressed = compress::compress(command, &combined, exit_code).text;
    let mut text = cut_to_char_boundary(&compressed, MAX_OUTPUT_BYTES).to_string();
    if compressed.len() > MAX_OUTPUT_BYTES {
        text.push_str("\n[output cut at 30 KB]");
    }
    let code = exit_code.unwrap_or(1);
    if code != 0 {
        text.push_str(&format!("\n[exit code {code}]"));
    }
    ToolOutput { text, is_error: code != 0 }
}

fn combined_text(output: &Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    if !errors.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&errors);
    }
    text
}

fn find_bash() -> Option<PathBuf> {
    let known = [r"C:\Program Files\Git\bin\bash.exe", r"C:\Program Files (x86)\Git\bin\bash.exe"].map(PathBuf::from);
    let on_path = std::env::var("PATH")
        .unwrap_or_default()
        .split(';')
        .map(|folder| PathBuf::from(folder).join("bash.exe"))
        .collect::<Vec<_>>();
    known.into_iter().chain(on_path).find(|candidate| candidate.is_file() && !is_wsl_launcher(candidate))
}

fn is_wsl_launcher(path: &Path) -> bool {
    let lowered = path.to_string_lossy().to_lowercase();
    lowered.contains(r"\windows\system32") || lowered.contains(r"\windowsapps")
}
