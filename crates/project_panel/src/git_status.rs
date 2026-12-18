//! `git status` for the panel's colors: one status per path, folders take the strongest status inside.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::file_ops::hidden_command;

/// Weakest to strongest: when a folder holds several, the strongest shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GitKind {
    Added,
    Modified,
    /// Deleted or in conflict.
    Deleted,
}

pub type GitStatus = HashMap<PathBuf, GitKind>;

pub fn read(root: &Path) -> GitStatus {
    let Some(top) = run_git(root, &["rev-parse", "--show-toplevel"]) else { return GitStatus::new() };
    let Some(output) = run_git(root, &["--no-optional-locks", "status", "--porcelain=v1", "-z", "--untracked-files=all"]) else { return GitStatus::new() };
    parse_porcelain(&output, Path::new(top.trim()))
}

fn run_git(folder: &Path, args: &[&str]) -> Option<String> {
    if let Some(wsl) = remote_wsl::WslPath::parse(&folder.to_string_lossy()) {
        let args: Vec<String> = args.iter().map(|arg| remote_wsl::windows_paths_to_linux(arg, &wsl.distro)).collect();
        let mut command = remote_wsl::WslCommand::new(wsl.distro.clone(), wsl.linux_str(), "git", args).into_command();
        command.stdin(std::process::Stdio::null());
        let output = command.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        return Some(remote_wsl::linux_paths_to_windows(&stdout, &wsl.distro, remote_wsl::WslPathStyle::Localhost));
    }
    let output = hidden_command("git").arg("-C").arg(folder).args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `git status --porcelain=v1 -z` text: `XY path` records, a rename is followed by its old path.
pub fn parse_porcelain(output: &str, top: &Path) -> GitStatus {
    let mut status = GitStatus::new();
    let mut records = output.split('\0').filter(|record| record.len() > 3);
    while let Some(record) = records.next() {
        let (codes, relative) = record.split_at(3);
        let codes = &codes[..2];
        if codes.starts_with('R') || codes.starts_with('C') {
            records.next();
        }
        let path = top.join(relative.trim_end_matches('/'));
        remember(&mut status, &path, top, kind_of(codes));
    }
    status
}

fn kind_of(codes: &str) -> GitKind {
    let conflict = codes.contains('U') || codes == "AA" || codes == "DD";
    if conflict || codes.contains('D') {
        GitKind::Deleted
    } else if codes == "??" || codes.contains('A') {
        GitKind::Added
    } else {
        GitKind::Modified
    }
}

fn remember(status: &mut GitStatus, path: &Path, top: &Path, kind: GitKind) {
    for ancestor in path.ancestors().take_while(|ancestor| *ancestor != top) {
        let strongest = status.get(ancestor).map_or(kind, |known| (*known).max(kind));
        status.insert(ancestor.to_path_buf(), strongest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_records_become_kinds_and_folders_take_the_strongest() {
        let top = Path::new("repo");
        let output = "?? new.txt\0 M src/a.rs\0R  b.rs\0old.rs\0UU c.rs\0A  src/d.rs\0";
        let status = parse_porcelain(output, top);
        assert_eq!(status.get(&top.join("new.txt")), Some(&GitKind::Added));
        assert_eq!(status.get(&top.join("src").join("a.rs")), Some(&GitKind::Modified));
        assert_eq!(status.get(&top.join("src").join("d.rs")), Some(&GitKind::Added));
        assert_eq!(status.get(&top.join("src")), Some(&GitKind::Modified));
        assert_eq!(status.get(&top.join("b.rs")), Some(&GitKind::Modified));
        assert_eq!(status.get(&top.join("c.rs")), Some(&GitKind::Deleted));
        assert_eq!(status.get(&top.join("old.rs")), None);
        assert_eq!(status.get(top), None);
    }
}
