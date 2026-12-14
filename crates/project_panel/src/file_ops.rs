//! Plain disk work for the panel: copy names, copy and move, Recycle Bin, Explorer and terminal.

use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command that does not flash a console window.
pub fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// `name` when free, else `name copy.ext`, `name copy 1.ext`, ... like Zed.
pub fn unique_name(name: &str, is_dir: bool, exists: impl Fn(&str) -> bool) -> String {
    if !exists(name) {
        return name.to_string();
    }
    let (stem, extension) = split_extension(name, is_dir);
    let mut number = 0;
    loop {
        let suffix = if number == 0 { " copy".to_string() } else { format!(" copy {number}") };
        let candidate = format!("{stem}{suffix}{extension}");
        if !exists(&candidate) {
            return candidate;
        }
        number += 1;
    }
}

fn split_extension(name: &str, is_dir: bool) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && !is_dir => name.split_at(dot),
        _ => (name, ""),
    }
}

pub fn unique_path_in(folder: &Path, name: &str, is_dir: bool) -> PathBuf {
    folder.join(unique_name(name, is_dir, |candidate| folder.join(candidate).exists()))
}

/// `src/a.rs` for `<root>/src/a.rs`; forward slashes; empty for the root itself.
pub fn relative_path(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

/// Where `path` lives after `from` moved to `to` (unchanged when it was not inside `from`).
pub fn remap_path(path: &Path, from: &Path, to: &Path) -> PathBuf {
    match path.strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.to_path_buf(),
        Ok(rest) => to.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

pub fn is_valid_name(name: &str) -> bool {
    let forbidden = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    !name.is_empty() && name != "." && name != ".." && !name.contains(forbidden) && !name.ends_with('.') && !name.ends_with(' ')
}

pub fn copy_recursive(from: &Path, to: &Path) -> Result<(), String> {
    if to.starts_with(from) {
        return Err(format!("cannot copy {} into itself", from.display()));
    }
    if from.is_dir() {
        std::fs::create_dir_all(to).map_err(|error| format!("could not create {}: {error}", to.display()))?;
        let children = std::fs::read_dir(from).map_err(|error| format!("could not read {}: {error}", from.display()))?;
        for child in children.flatten() {
            copy_recursive(&child.path(), &to.join(child.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ()).map_err(|error| format!("could not copy {}: {error}", from.display()))
    }
}

/// A rename, or copy then remove when the target is on another drive.
pub fn move_path(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_recursive(from, to)?;
    remove_permanently(from)
}

fn remove_permanently(path: &Path) -> Result<(), String> {
    let result = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    result.map_err(|error| format!("could not delete {}: {error}", path.display()))
}

const RECYCLE_SCRIPT: &str = "Add-Type -AssemblyName Microsoft.VisualBasic; $item = $env:MIRAI_RECYCLE_PATH; \
    if (Test-Path -LiteralPath $item -PathType Container) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($item, 'OnlyErrorDialogs', 'SendToRecycleBin') } \
    else { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($item, 'OnlyErrorDialogs', 'SendToRecycleBin') }";

/// Moves `path` to the Windows Recycle Bin. Never deletes for good: a failure is reported instead.
#[cfg(windows)]
pub fn move_to_recycle_bin(path: &Path) -> Result<(), String> {
    let output = hidden_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", RECYCLE_SCRIPT])
        .env("MIRAI_RECYCLE_PATH", path.to_string_lossy().replace('/', "\\"))
        .output()
        .map_err(|error| format!("could not start PowerShell: {error}"))?;
    if output.status.success() && !path.exists() {
        Ok(())
    } else {
        Err(format!("could not move {} to the Recycle Bin: {}", path.display(), String::from_utf8_lossy(&output.stderr).trim()))
    }
}

#[cfg(not(windows))]
pub fn move_to_recycle_bin(path: &Path) -> Result<(), String> {
    remove_permanently(path)
}

pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    let target = path.to_string_lossy().replace('/', "\\");
    Command::new("explorer").arg(format!("/select,{target}")).spawn().map(|_| ()).map_err(|error| format!("could not open Explorer: {error}"))
}

pub fn open_terminal(folder: &Path) -> Result<(), String> {
    hidden_command("cmd.exe")
        .args(["/C", "start", "Mirai terminal", "cmd.exe", "/K"])
        .current_dir(folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("could not open a terminal: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_names_stay_and_taken_names_get_copy_suffixes() {
        let taken = ["a.txt", "a copy.txt", "notes", "notes copy"];
        let exists = |name: &str| taken.contains(&name);
        assert_eq!(unique_name("b.txt", false, exists), "b.txt");
        assert_eq!(unique_name("a.txt", false, exists), "a copy 1.txt");
        assert_eq!(unique_name("notes", true, exists), "notes copy 1");
        assert_eq!(unique_name(".env", false, |name| name == ".env"), ".env copy");
    }

    #[test]
    fn relative_paths_use_forward_slashes() {
        let root = Path::new("project");
        assert_eq!(relative_path(root, &root.join("src").join("a.rs")), "src/a.rs");
        assert_eq!(relative_path(root, root), "");
    }

    #[test]
    fn names_with_separators_are_rejected() {
        assert!(is_valid_name("main.rs"));
        assert!(!is_valid_name("a/b"));
        assert!(!is_valid_name(""));
        assert!(!is_valid_name(".."));
    }

    #[test]
    fn folders_copy_recursively_but_not_into_themselves() {
        let base = std::env::temp_dir().join(format!("mirai-copy-test-{}", std::process::id()));
        std::fs::create_dir_all(base.join("from").join("inner")).unwrap();
        std::fs::write(base.join("from").join("inner").join("x.txt"), "x").unwrap();
        let copied = copy_recursive(&base.join("from"), &base.join("to"));
        let into_itself = copy_recursive(&base.join("from"), &base.join("from").join("sub"));
        let has_file = base.join("to").join("inner").join("x.txt").is_file();
        std::fs::remove_dir_all(&base).unwrap();
        assert!(copied.is_ok() && has_file);
        assert!(into_itself.is_err());
    }
}
