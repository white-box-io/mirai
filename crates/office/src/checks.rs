//! Per-project check commands that run on this computer after an agent turn that changed files.
//! They never touch a server: the command runs in the local project folder and nothing else.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CHECK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const XAMPP_PHP: &str = "F:/Apache/xampp/php/php.exe";

/// When a check runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CheckTrigger {
    /// When a changed file matches the glob (like `**/*.php`). `{file}` in the command runs it once per matching file.
    OnChanged { glob: String },
    Always,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckCommand {
    pub name: String,
    pub command: String,
    pub on: CheckTrigger,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

fn enabled_by_default() -> bool {
    true
}

/// Command of the check that parses changed JSON files itself (no external tool).
pub const BUILTIN_JSON: &str = "builtin:json";

/// What a project with no saved checks runs: PHP lint, JS syntax and JSON validity.
pub fn default_checks() -> Vec<CheckCommand> {
    presets().into_iter().filter(|preset| ["php lint", "JS syntax", "JSON valid"].contains(&preset.name.as_str())).collect()
}

/// The project's own checks, or the defaults when it has none saved.
pub fn effective_checks(saved: &[CheckCommand]) -> Vec<CheckCommand> {
    if saved.is_empty() { default_checks() } else { saved.to_vec() }
}

pub fn presets() -> Vec<CheckCommand> {
    let check = |name: &str, command: &str, on: CheckTrigger| CheckCommand { name: name.into(), command: command.into(), on, enabled: true };
    vec![
        check("php lint", "php -l \"{file}\"", CheckTrigger::OnChanged { glob: "**/*.php".into() }),
        check("JS syntax", "node --check \"{file}\"", CheckTrigger::OnChanged { glob: "**/*.{js,mjs,cjs}".into() }),
        check("JSON valid", BUILTIN_JSON, CheckTrigger::OnChanged { glob: "**/*.json".into() }),
        check("cargo check", "cargo check", CheckTrigger::OnChanged { glob: "**/*.rs".into() }),
        check("npm build", "npm run build", CheckTrigger::OnChanged { glob: "**/*.{js,jsx,ts,tsx,css}".into() }),
        check("npm test", "npm test", CheckTrigger::OnChanged { glob: "**/*.{js,jsx,ts,tsx}".into() }),
    ]
}

/// A check with the changed files it applies to.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectedCheck {
    pub check: CheckCommand,
    pub files: Vec<String>,
}

pub fn matches_glob(glob: &str, relative_path: &str) -> bool {
    let path = relative_path.replace('\\', "/");
    globset::GlobBuilder::new(glob.trim())
        .case_insensitive(true)
        .build()
        .map(|compiled| compiled.compile_matcher().is_match(path.trim_start_matches("./")))
        .unwrap_or(false)
}

/// Name of the check made from an old single "check command".
pub const OLD_COMMAND_CHECK_NAME: &str = "project check";

/// Adds a single command as an always-run check, unless a check already runs that command. True when added.
pub fn add_single_command(checks: &mut Vec<CheckCommand>, command: &str) -> bool {
    let command = command.trim();
    if command.is_empty() || checks.iter().any(|check| check.command.trim() == command) {
        return false;
    }
    checks.push(CheckCommand { name: OLD_COMMAND_CHECK_NAME.into(), command: command.into(), on: CheckTrigger::Always, enabled: true });
    true
}

pub fn glob_is_valid(glob: &str) -> bool {
    globset::Glob::new(glob.trim()).is_ok()
}

/// The enabled checks that apply to these changed files (paths relative to the project folder).
pub fn select_checks(checks: &[CheckCommand], changed_files: &[String]) -> Vec<SelectedCheck> {
    if changed_files.is_empty() {
        return Vec::new();
    }
    checks
        .iter()
        .filter(|check| check.enabled && !check.command.trim().is_empty())
        .filter_map(|check| {
            let files: Vec<String> = match &check.on {
                CheckTrigger::Always => changed_files.to_vec(),
                CheckTrigger::OnChanged { glob } => changed_files.iter().filter(|file| matches_glob(glob, file)).cloned().collect(),
            };
            (!files.is_empty()).then(|| SelectedCheck { check: check.clone(), files })
        })
        .collect()
}

/// The shell lines to run: one per file when the command has `{file}`, else one.
pub fn command_lines(selected: &SelectedCheck) -> Vec<String> {
    let command = selected.check.command.trim();
    if command.contains("{file}") {
        selected.files.iter().map(|file| command.replace("{file}", file)).collect()
    } else {
        vec![command.to_string()]
    }
}

/// `php` that is not on PATH becomes the XAMPP copy when that exists.
pub fn resolve_php(command: &str, php_on_path: bool, fallback: Option<&str>) -> String {
    let is_php = command == "php" || command.starts_with("php ");
    match (is_php, php_on_path, fallback) {
        (true, false, Some(path)) => format!("\"{path}\"{}", &command[3..]),
        _ => command.to_string(),
    }
}

fn program_on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|folder| ["exe", "cmd", "bat"].iter().any(|extension| folder.join(format!("{name}.{extension}")).is_file()) || folder.join(name).is_file())
}

/// Tools whose absence skips a check instead of failing it.
const SKIPPABLE_TOOLS: [&str; 4] = ["php", "node", "npm", "cargo"];

/// The tool a command line starts with when it is one of the skippable ones.
pub fn skippable_tool(line: &str) -> Option<&'static str> {
    let first = line.split_whitespace().next()?;
    SKIPPABLE_TOOLS.iter().copied().find(|tool| first == *tool)
}

fn tool_is_installed(tool: &str) -> bool {
    program_on_path(tool) || (tool == "php" && Path::new(XAMPP_PHP).is_file())
}

fn prepare(command: &str) -> String {
    let fallback = Path::new(XAMPP_PHP).is_file().then_some(XAMPP_PHP);
    resolve_php(command, program_on_path("php"), fallback)
}

#[derive(Debug, Clone, PartialEq)]
pub struct CheckOutcome {
    pub name: String,
    pub ok: bool,
    /// Everything the failing commands printed (empty when the check passed).
    pub output: String,
    /// The tool that is not installed; the check did not run.
    pub skipped_tool: Option<String>,
}

/// Parses each changed JSON file. (passed, one line per bad file)
pub fn check_json_files(folder: &Path, files: &[String]) -> (bool, String) {
    let problems: Vec<String> = files
        .iter()
        .filter_map(|file| {
            let text = match std::fs::read_to_string(folder.join(file)) {
                Ok(text) => text,
                Err(error) => return Some(format!("{file}: {error}")),
            };
            serde_json::from_str::<serde_json::Value>(&text).err().map(|error| format!("{file}: {error}"))
        })
        .collect();
    (problems.is_empty(), problems.join("\n"))
}

/// Runs one selected check in `folder`. The whole check gets `timeout`.
pub fn run_check(selected: &SelectedCheck, folder: &Path, timeout: Duration) -> CheckOutcome {
    let name = selected.check.name.clone();
    if selected.check.command.trim() == BUILTIN_JSON {
        let (ok, output) = check_json_files(folder, &selected.files);
        return CheckOutcome { name, ok, output, skipped_tool: None };
    }
    let missing = command_lines(selected).iter().find_map(|line| skippable_tool(line).filter(|tool| !tool_is_installed(tool)));
    if let Some(tool) = missing {
        return CheckOutcome { name, ok: true, output: String::new(), skipped_tool: Some(tool.to_string()) };
    }
    let deadline = Instant::now() + timeout;
    let mut failures: Vec<String> = Vec::new();
    for line in command_lines(selected) {
        let left = deadline.saturating_duration_since(Instant::now());
        let (ok, text) = run_line(&prepare(&line), folder, left);
        if !ok {
            let header = if selected.files.len() > 1 && selected.check.command.contains("{file}") { format!("$ {line}\n") } else { String::new() };
            failures.push(format!("{header}{}", text.trim()));
        }
    }
    CheckOutcome { name, ok: failures.is_empty(), output: failures.join("\n\n"), skipped_tool: None }
}

fn shell_command(line: &str) -> std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let mut command = std::process::Command::new("cmd");
        command.raw_arg(format!("/S /C \"{line}\""));
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = std::process::Command::new("sh");
        command.args(["-c", line]);
        command
    }
}

fn drain(mut reader: impl std::io::Read + Send + 'static, buffer: Arc<Mutex<Vec<u8>>>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(count) = reader.read(&mut chunk) {
            if count == 0 {
                break;
            }
            buffer.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend_from_slice(&chunk[..count]);
        }
    })
}

fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).creation_flags(0x0800_0000).output();
    }
    let _ = child.kill();
}

/// (passed, output). A command that cannot start or runs past the timeout counts as failed.
fn run_line(line: &str, folder: &Path, timeout: Duration) -> (bool, String) {
    let mut command = shell_command(line);
    command.current_dir(folder).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return (false, format!("could not start: {error}")),
    };
    let output = Arc::new(Mutex::new(Vec::new()));
    let readers: Vec<_> = [child.stdout.take().map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>), child.stderr.take().map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>)]
        .into_iter()
        .flatten()
        .map(|pipe| drain(pipe, output.clone()))
        .collect();
    let deadline = Instant::now() + timeout;
    let passed = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status.success()),
            Ok(None) if Instant::now() >= deadline => break None,
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => break Some(false),
        }
    };
    if passed.is_none() {
        kill_tree(&mut child);
        let _ = child.wait();
    }
    for reader in readers {
        let _ = reader.join();
    }
    let text = String::from_utf8_lossy(&output.lock().unwrap_or_else(|poisoned| poisoned.into_inner())).into_owned();
    match passed {
        Some(passed) => (passed, text),
        None => (false, format!("{text}\n[timed out after {} minutes]", timeout.as_secs() / 60)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, command: &str, on: CheckTrigger) -> CheckCommand {
        CheckCommand { name: name.into(), command: command.into(), on, enabled: true }
    }

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn php_check_picks_only_php_files() {
        let checks = vec![check("php lint", "php -l \"{file}\"", CheckTrigger::OnChanged { glob: "**/*.php".into() })];
        let selected = select_checks(&checks, &files(&["app/a.php", "web/b.js", "c.PHP", "readme.md"]));
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].files, files(&["app/a.php", "c.PHP"]));
    }

    #[test]
    fn a_check_with_no_matching_file_is_skipped() {
        let checks = vec![check("cargo check", "cargo check", CheckTrigger::OnChanged { glob: "**/*.rs".into() })];
        assert!(select_checks(&checks, &files(&["a.js", "b.css"])).is_empty());
    }

    #[test]
    fn always_runs_for_any_change_but_not_for_none() {
        let checks = vec![check("tests", "npm test", CheckTrigger::Always)];
        assert_eq!(select_checks(&checks, &files(&["x.txt"])).len(), 1);
        assert!(select_checks(&checks, &[]).is_empty());
    }

    #[test]
    fn disabled_and_empty_commands_never_run() {
        let mut off = check("off", "npm test", CheckTrigger::Always);
        off.enabled = false;
        let empty = check("empty", "  ", CheckTrigger::Always);
        assert!(select_checks(&[off, empty], &files(&["a.js"])).is_empty());
    }

    #[test]
    fn simple_glob_without_folder_prefix_matches_nested_files() {
        assert!(matches_glob("*.php", "app\\deep\\a.php"));
        assert!(matches_glob("src/**/*.rs", "src/x/y.rs"));
        assert!(!matches_glob("src/**/*.rs", "tests/y.rs"));
        assert!(!matches_glob("[", "a.php"));
    }

    #[test]
    fn file_placeholder_runs_once_per_file() {
        let selected = SelectedCheck { check: check("php lint", "php -l \"{file}\"", CheckTrigger::Always), files: files(&["a.php", "b.php"]) };
        assert_eq!(command_lines(&selected), ["php -l \"a.php\"", "php -l \"b.php\""]);
        let whole = SelectedCheck { check: check("cargo", "cargo check", CheckTrigger::Always), files: files(&["a.rs", "b.rs"]) };
        assert_eq!(command_lines(&whole), ["cargo check"]);
    }

    #[test]
    fn php_falls_back_to_xampp_only_when_missing_from_path() {
        assert_eq!(resolve_php("php -l a.php", true, Some("F:/x/php.exe")), "php -l a.php");
        assert_eq!(resolve_php("php -l a.php", false, Some("F:/x/php.exe")), "\"F:/x/php.exe\" -l a.php");
        assert_eq!(resolve_php("php -l a.php", false, None), "php -l a.php");
        assert_eq!(resolve_php("phpunit", false, Some("F:/x/php.exe")), "phpunit");
    }

    #[test]
    fn a_passing_and_a_failing_command_report_correctly() {
        let folder = std::env::temp_dir();
        let pass = SelectedCheck { check: check("pass", "exit 0", CheckTrigger::Always), files: files(&["a"]) };
        let fail = SelectedCheck { check: check("fail", "echo broken && exit 1", CheckTrigger::Always), files: files(&["a"]) };
        assert!(run_check(&pass, &folder, Duration::from_secs(30)).ok);
        let outcome = run_check(&fail, &folder, Duration::from_secs(30));
        assert!(!outcome.ok && outcome.output.contains("broken"));
    }

    #[test]
    fn an_old_command_becomes_one_always_check_only_once() {
        let mut checks = Vec::new();
        assert!(add_single_command(&mut checks, " npm test "));
        assert!(!add_single_command(&mut checks, "npm test"));
        assert!(!add_single_command(&mut checks, "  "));
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].on, CheckTrigger::Always);
        assert_eq!(checks[0].command, "npm test");
    }

    #[test]
    fn a_project_without_checks_gets_php_js_and_json() {
        let names: Vec<String> = effective_checks(&[]).into_iter().map(|check| check.name).collect();
        assert_eq!(names, ["php lint", "JS syntax", "JSON valid"]);
        let own = vec![check("mine", "npm test", CheckTrigger::Always)];
        assert_eq!(effective_checks(&own), own);
        let selected = select_checks(&default_checks(), &files(&["a.php", "b.mjs", "c.json", "d.css"]));
        let picked: Vec<(&str, usize)> = selected.iter().map(|item| (item.check.name.as_str(), item.files.len())).collect();
        assert_eq!(picked, [("php lint", 1), ("JS syntax", 1), ("JSON valid", 1)]);
    }

    #[test]
    fn json_check_parses_changed_files_and_names_the_bad_one() {
        let folder = std::env::temp_dir().join(format!("mirai-json-check-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("good.json"), "{\"a\": [1, 2]}").unwrap();
        std::fs::write(folder.join("bad.json"), "{\"a\": ").unwrap();
        let good = SelectedCheck { check: presets().into_iter().find(|preset| preset.name == "JSON valid").unwrap(), files: files(&["good.json"]) };
        assert!(run_check(&good, &folder, Duration::from_secs(5)).ok);
        let both = SelectedCheck { files: files(&["good.json", "bad.json"]), ..good };
        let outcome = run_check(&both, &folder, Duration::from_secs(5));
        assert!(!outcome.ok && outcome.output.starts_with("bad.json:") && !outcome.output.contains("good.json"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn only_known_tools_can_be_skipped() {
        assert_eq!(skippable_tool("php -l \"a.php\""), Some("php"));
        assert_eq!(skippable_tool("node --check a.js"), Some("node"));
        assert_eq!(skippable_tool("echo hi"), None);
        assert_eq!(skippable_tool("phpunit"), None);
    }

    #[test]
    fn presets_are_valid_and_enabled() {
        let presets = presets();
        assert_eq!(presets.len(), 6);
        assert!(presets.iter().all(|preset| preset.enabled));
        assert!(matches_glob("**/*.{js,jsx,ts,tsx,css}", "src/a.tsx"));
    }
}
