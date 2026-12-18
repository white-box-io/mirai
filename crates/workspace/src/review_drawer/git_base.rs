//! "Uncommitted" scope of the review drawer: every file that differs from HEAD in the thread's repo (tracked
//! changes and new untracked files), each compared with its HEAD text. Runs git off the UI thread.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use office::git_checkpoints::BaseText;

/// Stops a huge working tree (a vendored folder, generated files) from freezing the drawer.
const MAX_FILES: usize = 300;
const MAX_FILE_BYTES: u64 = 1_000_000;

fn git(folder: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    output.status.success().then_some(output.stdout)
}

fn names(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes.split(|byte| *byte == 0).filter(|name| !name.is_empty()).map(|name| String::from_utf8_lossy(name).into_owned())
}

/// (absolute path, HEAD text) of each changed file, sorted by path. Empty when the folder is not a git repo.
pub(super) fn uncommitted_files(cwd: &str) -> Vec<(String, BaseText)> {
    let folder = Path::new(cwd);
    let Some(top) = git(folder, &["rev-parse", "--show-toplevel"]) else { return Vec::new() };
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim());
    let mut relative: Vec<String> = git(&top, &["diff", "HEAD", "--name-only", "-z"]).map(|out| names(&out).collect()).unwrap_or_default();
    let untracked: Vec<String> = git(&top, &["ls-files", "--others", "--exclude-standard", "-z"]).map(|out| names(&out).collect()).unwrap_or_default();
    relative.extend(untracked.iter().cloned());
    relative.sort();
    relative.dedup();
    relative
        .into_iter()
        .filter(|name| std::fs::metadata(top.join(name)).map_or(true, |meta| meta.len() <= MAX_FILE_BYTES))
        .take(MAX_FILES)
        .map(|name| {
            let head = if untracked.contains(&name) { None } else { git(&top, &["show", &format!("HEAD:{name}")]) };
            let base = match head {
                Some(bytes) => BaseText { text: String::from_utf8_lossy(&bytes).into_owned(), existed: true },
                None => BaseText { text: String::new(), existed: false },
            };
            (top.join(&name).to_string_lossy().into_owned(), base)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn lists_changed_and_new_files_with_head_text() {
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| assert!(Command::new("git").arg("-C").arg(dir.path()).args(args).output().unwrap().status.success());
        run(&["init", "-q"]);
        std::fs::write(dir.path().join("a.txt"), "old\n").unwrap();
        run(&["add", "."]);
        run(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "base"]);
        std::fs::write(dir.path().join("a.txt"), "new\n").unwrap();
        std::fs::write(dir.path().join("b.txt"), "added\n").unwrap();
        let files = uncommitted_files(&dir.path().to_string_lossy());
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].1.text.replace("\r\n", "\n"), "old\n");
        assert!(files[0].1.existed);
        assert!(!files[1].1.existed);
    }
}
