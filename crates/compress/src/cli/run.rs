use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FAILED_TO_START: i32 = 127;

/// Runs the command through the shell, prints its compressed output, returns its exit code.
pub fn run(command_words: &[String]) -> i32 {
    let command = command_words.join(" ");
    if command.trim().is_empty() {
        eprintln!("mirai-compress run: no command");
        return 2;
    }
    let output = match run_in_shell(&command) {
        Ok(output) => output,
        Err(error) => {
            eprintln!("mirai-compress run: {error}");
            return FAILED_TO_START;
        }
    };
    let exit_code = output.status.code().unwrap_or(1);
    let combined = combined_text(&output);
    let compressed = crate::compress(&command, &combined, Some(exit_code));
    super::gain_log::append(&command, compressed.filter, combined.len(), compressed.text.len());
    let _ = std::io::stdout().write_all(compressed.text.as_bytes());
    exit_code
}

fn run_in_shell(command: &str) -> std::io::Result<Output> {
    let Some(bash) = find_bash() else { return Command::new("cmd").args(["/C", command]).output() };
    match Command::new(bash).args(["-c", command]).output() {
        Err(error) if error.kind() == ErrorKind::NotFound => Command::new("cmd").args(["/C", command]).output(),
        other => other,
    }
}

/// Git Bash, never the WSL `bash.exe` in System32: WSL has its own PATH, so cargo, node and git
/// from Windows are missing there.
fn find_bash() -> Option<PathBuf> {
    let known = [r"C:\Program Files\Git\bin\bash.exe", r"C:\Program Files (x86)\Git\bin\bash.exe"].map(PathBuf::from);
    let on_path = std::env::var("PATH").unwrap_or_default().split(';').map(|folder| PathBuf::from(folder).join("bash.exe")).collect::<Vec<_>>();
    known.into_iter().chain(on_path).find(|candidate| candidate.is_file() && !is_wsl_launcher(candidate))
}

fn is_wsl_launcher(path: &Path) -> bool {
    let lowered = path.to_string_lossy().to_lowercase();
    lowered.contains(r"\windows\system32") || lowered.contains(r"\windowsapps")
}

fn combined_text(output: &Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    if !text.is_empty() && !text.ends_with('\n') && !errors.is_empty() {
        text.push('\n');
    }
    text.push_str(&errors);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_of_the_child_is_returned() {
        assert_eq!(run(&["exit 3".to_string()]), 3);
        assert_eq!(run(&["exit 0".to_string()]), 0);
    }

    #[test]
    fn empty_command_is_refused() {
        assert_eq!(run(&[]), 2);
    }
}
