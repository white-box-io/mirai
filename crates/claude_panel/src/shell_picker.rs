//! Installed shells for the bottom panel's shell menu, opening one, and the default shell saved
//! in `~/.mirai/terminal_shell.json`.

use gpui_kit::*;
use terminal::shells::{self, ShellSpec};

use crate::ClaudePanel;

fn default_file() -> std::path::PathBuf {
    paths::mirai_dir().join("terminal_shell.json")
}

fn read_default_key_from_disk() -> Option<String> {
    let text = std::fs::read_to_string(default_file()).ok()?;
    serde_json::from_str::<String>(&text).ok()
}

fn default_key_cache() -> &'static std::sync::Mutex<Option<Option<String>>> {
    static CACHE: std::sync::Mutex<Option<Option<String>>> = std::sync::Mutex::new(None);
    &CACHE
}

/// The shell chosen in Settings → Terminal, else the one in `terminal_shell.json`, read from disk once.
pub(crate) fn load_default_key() -> Option<String> {
    let from_settings = agent::store::load_preferences().terminal_shell;
    if !from_settings.is_empty() {
        return Some(from_settings);
    }
    let mut cache = default_key_cache().lock().ok()?;
    cache.get_or_insert_with(read_default_key_from_disk).clone()
}

fn scrollback_file() -> std::path::PathBuf {
    paths::mirai_dir().join("terminal_scrollback.json")
}

/// Reads the saved scrollback size and gives it to the terminal crate; new terminals use it.
pub(crate) fn apply_saved_scrollback() {
    let saved = std::fs::read_to_string(scrollback_file()).ok().and_then(|text| serde_json::from_str::<usize>(&text).ok());
    if let Some(lines) = saved {
        terminal::set_scrollback_lines(lines);
    }
}

/// The installed shells as (key, menu label) for the bottom panel's shell menu; the saved default is marked.
pub fn shell_choices() -> Vec<(String, String)> {
    let default_key = load_default_key();
    installed_shells()
        .iter()
        .map(|shell| {
            let label = if default_key.as_deref() == Some(shell.key) { format!("{} (default)", shell.label) } else { shell.label.to_string() };
            (shell.key.to_string(), label)
        })
        .collect()
}

impl ClaudePanel {
    pub(crate) fn shell_folder(&self) -> String {
        match self.current_project() {
            Some((folder, _)) => folder,
            None => {
                let working_folder = self.hub.read().working_folder.clone();
                if working_folder.is_empty() { std::env::var("USERPROFILE").unwrap_or_default() } else { working_folder }
            }
        }
    }

    pub(crate) fn open_shell(&mut self, shell: &ShellSpec, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.shell_folder();
        let command = shell_command(shell, &folder);
        self.open_terminal_command_tab(shell.label.to_string(), command, window, cx);
    }

    /// The saved default shell (else the first installed) in `folder`, for a split pane.
    pub(crate) fn default_shell_command(&self, folder: &str) -> Option<terminal::TerminalCommand> {
        let installed = installed_shells();
        let key = load_default_key();
        shells::pick_default(&installed, key.as_deref()).map(|shell| shell_command(shell, folder))
    }

    /// The saved default shell (else the first installed) in a new tab, in the panel's project folder.
    /// Sets `terminal_error` when no shell is installed, so a bottom panel does not retry every frame.
    pub(crate) fn open_default_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let installed = installed_shells();
        let key = load_default_key();
        match shells::pick_default(&installed, key.as_deref()) {
            Some(shell) => self.open_shell(shell, window, cx),
            None => {
                self.terminal_error = Some("No shell found on this computer.".to_string());
                cx.notify();
            }
        }
    }

    /// Opens the installed shell with this key (from `shell_choices`) in a new terminal tab.
    pub fn open_shell_by_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shell) = installed_shells().into_iter().find(|shell| shell.key == key) else { return };
        self.open_shell(&shell, window, cx);
    }
}

fn shell_command(shell: &ShellSpec, folder: &str) -> terminal::TerminalCommand {
    if let Some(command) = wsl_terminal_command(folder) {
        return command;
    }
    let mut args = shell.args.clone();
    if shell.key == "wsl" {
        args.extend(["--cd".to_string(), folder.to_string()]);
    }
    terminal::TerminalCommand { program: shell.program.clone(), args, cwd: terminal_cwd(folder), env: terminal_env() }
}

pub(crate) fn wsl_terminal_command(folder: &str) -> Option<terminal::TerminalCommand> {
    let wsl = remote_wsl::WslPath::parse(folder)?;
    let command = remote_wsl::build_terminal_command(&wsl.distro, &wsl.linux_str());
    let program = command.get_program().to_string_lossy().into_owned();
    let args = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
    Some(terminal::TerminalCommand { program, args, cwd: terminal_cwd(folder), env: terminal_env() })
}

pub(crate) fn terminal_env() -> std::collections::HashMap<String, String> {
    let mut env: std::collections::HashMap<String, String> = std::env::vars().collect();
    env.insert("TERM".into(), "xterm-256color".into());
    env.insert("COLORTERM".into(), "truecolor".into());
    env
}

pub(crate) fn terminal_cwd(folder: &str) -> std::path::PathBuf {
    if remote_wsl::is_wsl_path(folder) {
        std::env::temp_dir()
    } else {
        std::path::PathBuf::from(folder)
    }
}

/// Shell detection checks the disk, so it runs once per app start, not on every frame.
fn installed_shells() -> Vec<ShellSpec> {
    static INSTALLED: std::sync::OnceLock<Vec<ShellSpec>> = std::sync::OnceLock::new();
    INSTALLED.get_or_init(shells::detect_shells).clone()
}
