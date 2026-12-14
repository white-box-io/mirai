//! Installed shells a new terminal can start. Path building is pure so it can be tested; only
//! `detect_shells` touches the disk and the environment.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct ShellSpec {
    /// Stable id saved as the default shell.
    pub key: &'static str,
    /// Name shown in the menu and on the tab.
    pub label: &'static str,
    pub program: String,
    pub args: Vec<String>,
}

/// The folders shell paths are built from.
#[derive(Clone, Debug, Default)]
pub struct ShellRoots {
    pub program_files: Vec<PathBuf>,
    pub local_programs: Option<PathBuf>,
    pub system_root: PathBuf,
}

impl ShellRoots {
    pub fn from_env() -> ShellRoots {
        let program_files = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|name| std::env::var_os(name)).map(PathBuf::from).collect();
        let local_programs = std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("Programs"));
        let system_root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:/Windows"));
        ShellRoots { program_files, local_programs, system_root }
    }
}

pub fn pwsh_candidates(roots: &ShellRoots) -> Vec<PathBuf> {
    roots.program_files.iter().map(|root| root.join("PowerShell").join("7").join("pwsh.exe")).collect()
}

pub fn git_bash_candidates(roots: &ShellRoots) -> Vec<PathBuf> {
    let installs = roots.program_files.iter().cloned().chain(roots.local_programs.clone());
    installs.map(|root| root.join("Git").join("bin").join("bash.exe")).collect()
}

pub fn windows_powershell_path(roots: &ShellRoots) -> PathBuf {
    roots.system_root.join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe")
}

pub fn system32_path(roots: &ShellRoots, file_name: &str) -> PathBuf {
    roots.system_root.join("System32").join(file_name)
}

fn first_existing(candidates: Vec<PathBuf>, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    candidates.into_iter().find(|path| exists(path))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Shells found with `exists`, in menu order. `pwsh_on_path` says `pwsh.exe` resolves on PATH.
pub fn shells_from(roots: &ShellRoots, pwsh_on_path: bool, exists: &dyn Fn(&Path) -> bool) -> Vec<ShellSpec> {
    let mut shells = Vec::new();
    let pwsh_program = first_existing(pwsh_candidates(roots), exists).map(|path| path_text(&path)).or_else(|| pwsh_on_path.then(|| "pwsh.exe".to_string()));
    if let Some(program) = pwsh_program {
        shells.push(ShellSpec { key: "pwsh", label: "PowerShell 7", program, args: vec!["-NoLogo".into()] });
    }
    let windows_powershell = windows_powershell_path(roots);
    let powershell_program = if exists(&windows_powershell) { path_text(&windows_powershell) } else { "powershell.exe".to_string() };
    shells.push(ShellSpec { key: "powershell", label: "Windows PowerShell", program: powershell_program, args: vec!["-NoLogo".into()] });
    shells.push(ShellSpec { key: "cmd", label: "Command Prompt", program: "cmd.exe".into(), args: Vec::new() });
    if let Some(path) = first_existing(git_bash_candidates(roots), exists) {
        shells.push(ShellSpec { key: "gitbash", label: "Git Bash", program: path_text(&path), args: vec!["--login".into(), "-i".into()] });
    }
    if exists(&system32_path(roots, "wsl.exe")) {
        shells.push(ShellSpec { key: "wsl", label: "WSL", program: "wsl.exe".into(), args: Vec::new() });
    }
    shells
}

fn pwsh_found_on_path() -> bool {
    let Some(path_variable) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path_variable).any(|folder| folder.join("pwsh.exe").is_file())
}

pub fn detect_shells() -> Vec<ShellSpec> {
    shells_from(&ShellRoots::from_env(), pwsh_found_on_path(), &|path| path.is_file())
}

/// The saved default if installed, else the first detected shell.
pub fn pick_default<'a>(shells: &'a [ShellSpec], saved_key: Option<&str>) -> Option<&'a ShellSpec> {
    saved_key.and_then(|key| shells.iter().find(|shell| shell.key == key)).or_else(|| shells.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> ShellRoots {
        ShellRoots { program_files: vec![PathBuf::from("C:/Program Files")], local_programs: Some(PathBuf::from("C:/Users/a/AppData/Local/Programs")), system_root: PathBuf::from("C:/Windows") }
    }

    #[::core::prelude::v1::test]
    fn builds_pwsh_and_git_bash_paths() {
        assert_eq!(pwsh_candidates(&roots()), vec![PathBuf::from("C:/Program Files").join("PowerShell").join("7").join("pwsh.exe")]);
        let git = git_bash_candidates(&roots());
        assert_eq!(git.len(), 2);
        assert!(git[1].ends_with("Git/bin/bash.exe") || git[1].ends_with("Git\\bin\\bash.exe"));
    }

    #[::core::prelude::v1::test]
    fn nothing_installed_gives_the_builtin_shells() {
        let shells = shells_from(&roots(), false, &|_| false);
        let keys: Vec<&str> = shells.iter().map(|shell| shell.key).collect();
        assert_eq!(keys, vec!["powershell", "cmd"]);
    }

    #[::core::prelude::v1::test]
    fn finds_git_bash_wsl_and_pwsh_on_path() {
        let wsl = system32_path(&roots(), "wsl.exe");
        let bash = git_bash_candidates(&roots())[0].clone();
        let shells = shells_from(&roots(), true, &|path| path == wsl || path == bash);
        let keys: Vec<&str> = shells.iter().map(|shell| shell.key).collect();
        assert_eq!(keys, vec!["pwsh", "powershell", "cmd", "gitbash", "wsl"]);
        assert_eq!(shells[0].program, "pwsh.exe");
        assert_eq!(shells[3].args, vec!["--login", "-i"]);
    }

    #[::core::prelude::v1::test]
    fn default_falls_back_to_first() {
        let shells = shells_from(&roots(), false, &|_| false);
        assert_eq!(pick_default(&shells, Some("cmd")).map(|shell| shell.key), Some("cmd"));
        assert_eq!(pick_default(&shells, Some("gone")).map(|shell| shell.key), Some("powershell"));
        assert_eq!(pick_default(&shells, None).map(|shell| shell.key), Some("powershell"));
    }
}
