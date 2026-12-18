//! What the terminal launcher can run: a shell, a leader CLI, or ssh to the project's server.

use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use std::path::PathBuf;

use crate::adapter::LeaderCli;

const ICON_SIZE: Pixels = px(16.);

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum RunKind {
    PowerShell,
    CommandPrompt,
    GitBash,
    Wsl,
    Agent(LeaderCli),
    Ssh,
}

impl RunKind {
    pub(crate) fn key(&self) -> String {
        match self {
            RunKind::PowerShell => "powershell".into(),
            RunKind::CommandPrompt => "cmd".into(),
            RunKind::GitBash => "gitbash".into(),
            RunKind::Wsl => "wsl".into(),
            RunKind::Agent(cli) => format!("agent:{}", cli.label()),
            RunKind::Ssh => "ssh".into(),
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<RunKind> {
        match key {
            "powershell" => Some(RunKind::PowerShell),
            "cmd" => Some(RunKind::CommandPrompt),
            "gitbash" => Some(RunKind::GitBash),
            "wsl" => Some(RunKind::Wsl),
            "ssh" => Some(RunKind::Ssh),
            _ => key.strip_prefix("agent:").and_then(LeaderCli::from_label).map(RunKind::Agent),
        }
    }

    /// The name in the Run list; `server` is the project's linked server for ssh.
    pub(crate) fn label(&self, server: Option<&str>) -> String {
        match self {
            RunKind::PowerShell => "PowerShell".into(),
            RunKind::CommandPrompt => "Command Prompt".into(),
            RunKind::GitBash => "Git Bash".into(),
            RunKind::Wsl => "WSL".into(),
            RunKind::Agent(LeaderCli::Claude) => "Claude Code".into(),
            RunKind::Agent(cli) => cli.label().into(),
            RunKind::Ssh => match server {
                Some(server) => format!("SSH · {server}"),
                None => "SSH".into(),
            },
        }
    }

    pub(crate) fn icon(&self, theme: &Theme) -> AnyElement {
        match self {
            RunKind::Agent(cli) => ui::brand_icon(brand_key(*cli), ICON_SIZE, theme),
            RunKind::Ssh => ui::mirai_icon("server").size(ICON_SIZE).text_color(theme.muted_foreground).into_any_element(),
            _ => ui::mirai_icon("terminal").size(ICON_SIZE).text_color(theme.muted_foreground).into_any_element(),
        }
    }

    /// The program and arguments of a shell; None for agents and ssh, which start another way.
    pub(crate) fn shell_command(&self, folder: &str) -> Option<(String, Vec<String>)> {
        if let Some(command) = crate::shell_picker::wsl_terminal_command(folder) {
            return Some((command.program, command.args));
        }
        match self {
            RunKind::PowerShell => Some(("powershell.exe".into(), vec!["-NoLogo".into()])),
            RunKind::CommandPrompt => Some(("cmd.exe".into(), Vec::new())),
            RunKind::GitBash => git_bash_path().map(|path| (path.to_string_lossy().into_owned(), vec!["--login".into(), "-i".into()])),
            RunKind::Wsl => Some(("wsl.exe".into(), vec!["--cd".into(), folder.into()])),
            RunKind::Agent(_) | RunKind::Ssh => None,
        }
    }
}

fn brand_key(cli: LeaderCli) -> &'static str {
    match cli {
        LeaderCli::Claude => "claude",
        LeaderCli::Codex => "codex",
        LeaderCli::OpenCode => "opencode",
        LeaderCli::Kiro => "kiro",
        LeaderCli::Antigravity => "agy",
        LeaderCli::Cline => "cline",
        LeaderCli::Freebuff => "freebuff",
    }
}

fn git_bash_path() -> Option<PathBuf> {
    let roots = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|name| std::env::var_os(name)).map(PathBuf::from);
    let local_programs = std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("Programs"));
    roots.chain(local_programs).map(|root| root.join("Git").join("bin").join("bash.exe")).find(|path| path.is_file())
}

fn wsl_installed() -> bool {
    let system_root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:/Windows"));
    system_root.join("System32").join("wsl.exe").is_file()
}

/// Every choice for the Run list, in order. Ssh only when the project has a linked server.
pub(crate) fn available_runs(has_server: bool) -> Vec<RunKind> {
    let mut runs = vec![RunKind::PowerShell, RunKind::CommandPrompt];
    if git_bash_path().is_some() {
        runs.push(RunKind::GitBash);
    }
    if wsl_installed() {
        runs.push(RunKind::Wsl);
    }
    runs.extend(LeaderCli::ALL.into_iter().map(RunKind::Agent));
    if has_server {
        runs.push(RunKind::Ssh);
    }
    runs
}
