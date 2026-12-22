//! Ways to open a provider login: a Windows Terminal tab, a Command Prompt or PowerShell window,
//! or a command copied for the user to paste. Command lines are passed raw, so cmd.exe never sees `\"`.

use anyhow::{Context, Result};
use base64::Engine as _;

use crate::accounts::NewAccount;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LoginMethod {
    #[default]
    Automatic,
    WindowsTerminal,
    CommandPrompt,
    WindowsPowerShell,
    PowerShell7,
    CopyCmdCommand,
    CopyPowerShellCommand,
}

pub const LOGIN_METHODS: [LoginMethod; 7] = [
    LoginMethod::Automatic,
    LoginMethod::WindowsTerminal,
    LoginMethod::CommandPrompt,
    LoginMethod::WindowsPowerShell,
    LoginMethod::PowerShell7,
    LoginMethod::CopyCmdCommand,
    LoginMethod::CopyPowerShellCommand,
];

impl LoginMethod {
    pub fn label(self) -> &'static str {
        match self {
            LoginMethod::Automatic => "Automatic",
            LoginMethod::WindowsTerminal => "Windows Terminal",
            LoginMethod::CommandPrompt => "Command Prompt",
            LoginMethod::WindowsPowerShell => "Windows PowerShell",
            LoginMethod::PowerShell7 => "PowerShell 7",
            LoginMethod::CopyCmdCommand => "Copy CMD command",
            LoginMethod::CopyPowerShellCommand => "Copy PowerShell command",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            LoginMethod::Automatic => "Windows Terminal, else a Command Prompt window",
            LoginMethod::WindowsTerminal => "new tab · wt.exe",
            LoginMethod::CommandPrompt => "new window · cmd.exe",
            LoginMethod::WindowsPowerShell => "new window · powershell.exe",
            LoginMethod::PowerShell7 => "new window · pwsh.exe",
            LoginMethod::CopyCmdCommand => "paste into any cmd window",
            LoginMethod::CopyPowerShellCommand => "paste into any PowerShell",
        }
    }

    pub fn copies_command(self) -> bool {
        matches!(self, LoginMethod::CopyCmdCommand | LoginMethod::CopyPowerShellCommand)
    }
}

fn runs_as_own_user(account: &NewAccount) -> bool {
    account.environment.iter().any(|(name, _)| name == "AGY_WINDOWS_USER")
}

/// The login as one cmd.exe line: `set "NAME=value" && "program" "arg"`.
pub fn cmd_command(account: &NewAccount) -> String {
    let mut line = String::new();
    if runs_as_own_user(account) {
        line.push_str("set \"PSModulePath=\" && ");
    } else {
        for (name, value) in &account.environment {
            line.push_str(&format!("set \"{name}={value}\" && "));
        }
    }
    line.push_str(&format!("\"{}\"", account.login_program));
    for arg in &account.login_args {
        line.push_str(&format!(" \"{arg}\""));
    }
    line
}

fn powershell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The login as one PowerShell line: `$env:NAME='value'; & 'program' 'arg'`.
pub fn powershell_command(account: &NewAccount) -> String {
    let mut line = String::new();
    if runs_as_own_user(account) {
        line.push_str("$env:PSModulePath=''; ");
    } else {
        for (name, value) in &account.environment {
            line.push_str(&format!("$env:{name}={}; ", powershell_quote(value)));
        }
    }
    line.push_str(&format!("& {}", powershell_quote(&account.login_program)));
    for arg in &account.login_args {
        line.push_str(&format!(" {}", powershell_quote(arg)));
    }
    line
}

/// The text to copy for a copy method; None for methods that open a window.
pub fn command_to_copy(account: &NewAccount, method: LoginMethod) -> Option<String> {
    match method {
        LoginMethod::CopyCmdCommand => Some(cmd_command(account)),
        LoginMethod::CopyPowerShellCommand => Some(powershell_command(account)),
        _ => None,
    }
}

fn encoded_powershell(line: &str) -> String {
    let utf16: Vec<u8> = line.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(utf16)
}

#[cfg(windows)]
fn spawn_raw(program: &str, raw_arguments: &str, new_console: bool) -> Result<()> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut command = std::process::Command::new(program);
    command.raw_arg(raw_arguments);
    if new_console {
        command.creation_flags(CREATE_NEW_CONSOLE);
    }
    command.spawn().with_context(|| format!("start {program}"))?;
    Ok(())
}

#[cfg(not(windows))]
fn spawn_raw(program: &str, _raw_arguments: &str, _new_console: bool) -> Result<()> {
    anyhow::bail!("{program}: logins open only on Windows")
}

fn open_windows_terminal(account: &NewAccount) -> Result<()> {
    // wt reads `;` as its own separator, so PowerShell goes in encoded; the cmd line has no `;`.
    let title = format!("login {}", account.id);
    spawn_raw("wt.exe", &format!("-w 0 new-tab --title \"{title}\" cmd /k {}", cmd_command(account)), false)
}

fn open_command_prompt(account: &NewAccount) -> Result<()> {
    spawn_raw("cmd.exe", &format!("/k title login {} && {}", account.id, cmd_command(account)), true)
}

fn open_powershell(program: &str, account: &NewAccount) -> Result<()> {
    spawn_raw(program, &format!("-NoExit -NoProfile -EncodedCommand {}", encoded_powershell(&powershell_command(account))), true)
}

/// Open the login with the chosen method. Copy methods open nothing: the caller copies `command_to_copy`.
pub fn open_login_with(account: &NewAccount, method: LoginMethod) -> Result<()> {
    match method {
        LoginMethod::Automatic => open_windows_terminal(account).or_else(|_| open_command_prompt(account)),
        LoginMethod::WindowsTerminal => open_windows_terminal(account).context("Windows Terminal (wt.exe) is not installed: pick Command Prompt or PowerShell"),
        LoginMethod::CommandPrompt => open_command_prompt(account),
        LoginMethod::WindowsPowerShell => open_powershell("powershell.exe", account),
        LoginMethod::PowerShell7 => open_powershell("pwsh.exe", account).context("PowerShell 7 (pwsh.exe) is not installed: pick Windows PowerShell"),
        LoginMethod::CopyCmdCommand | LoginMethod::CopyPowerShellCommand => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> NewAccount {
        NewAccount {
            id: "codex-02".into(),
            login_program: "C:\\Users\\me\\codex.exe".into(),
            login_args: vec!["login".into()],
            environment: vec![("CODEX_HOME".into(), "C:/Users/me/.codex-acct2".into())],
        }
    }

    #[test]
    fn cmd_line_has_plain_quotes() {
        assert_eq!(cmd_command(&sample()), "set \"CODEX_HOME=C:/Users/me/.codex-acct2\" && \"C:\\Users\\me\\codex.exe\" \"login\"");
    }

    #[test]
    fn powershell_line_quotes_single() {
        assert_eq!(powershell_command(&sample()), "$env:CODEX_HOME='C:/Users/me/.codex-acct2'; & 'C:\\Users\\me\\codex.exe' 'login'");
    }
}
