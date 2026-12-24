//! Applies one hunk patch with `git apply` (stage or revert) and re-reads a working diff. Blocking: run on a background thread.

use office::side_by_side::SideRow;
use std::io::Write as _;
use std::path::Path;
use std::process::Stdio;

use crate::git_cli::{self, ChangedFile};
use crate::git_ops;

const STAGE_ARGS: [&str; 4] = ["apply", "--cached", "--unidiff-zero", "-"];
const REVERT_ARGS: [&str; 4] = ["apply", "--reverse", "--unidiff-zero", "-"];

pub fn stage_patch(top: &Path, patch: &str) -> Result<(), String> {
    apply_patch(top, patch, &STAGE_ARGS)
}

pub fn stage_lines(top: &Path, path: &str, chosen_new: &[usize], chosen_old: &[usize]) -> Result<(), String> {
    let index_text = git_cli::run(top, ["show", &format!(":{path}")]).unwrap_or_default();
    let working_text = std::fs::read_to_string(top.join(path)).map_err(|error| error.to_string())?;
    let patch = crate::hunk_patch::patch_for_lines(path, &index_text, &working_text, chosen_new, chosen_old);
    if let Some(patch) = patch { apply_patch(top, &patch, &STAGE_ARGS)?; }
    Ok(())
}

pub fn unstage_lines(top: &Path, path: &str, chosen_new: &[usize], chosen_old: &[usize]) -> Result<(), String> {
    let head_text = git_cli::run(top, ["show", &format!("HEAD:{path}")]).unwrap_or_default();
    let index_text = git_cli::run(top, ["show", &format!(":{path}")]).unwrap_or_default();
    let patch = crate::hunk_patch::patch_for_lines(path, &head_text, &index_text, chosen_new, chosen_old);
    if let Some(patch) = patch { apply_patch(top, &patch, &["apply", "--cached", "--reverse", "--unidiff-zero", "-"])?; }
    Ok(())
}

/// Whether the index holds the same text as HEAD for this file (nothing staged yet).
pub fn index_matches_head(top: &Path, path: &str) -> bool {
    let head = git_cli::run(top, ["show", &format!("HEAD:{path}")]).unwrap_or_default();
    let index = git_cli::run(top, ["show", &format!(":{path}")]).unwrap_or_default();
    head == index
}

pub fn revert_patch(top: &Path, patch: &str) -> Result<(), String> {
    apply_patch(top, patch, &REVERT_ARGS)
}

/// Applies a patch to the working files again, after `revert_patch` took it out.
pub fn put_back_patch(top: &Path, patch: &str) -> Result<(), String> {
    apply_patch(top, patch, &["apply", "--unidiff-zero", "-"])
}

pub fn working_rows(top: &Path, path: &str) -> Vec<SideRow> {
    let file = ChangedFile { path: path.to_string(), original_path: None, staged: None, unstaged: None, untracked: false, conflicted: false };
    git_ops::working_diff(top, &file)
}

/// Tries the patch with LF lines, then with CRLF lines: the index or working file may use either.
fn apply_patch(top: &Path, patch: &str, args: &[&str]) -> Result<(), String> {
    match run_git_apply(top, patch, args) {
        Ok(()) => Ok(()),
        Err(lf_error) => run_git_apply(top, &with_crlf_body(patch), args).map_err(|_| lf_error),
    }
}

/// Changed lines (`-`/`+`) end in CRLF; the diff and hunk headers stay LF.
fn with_crlf_body(patch: &str) -> String {
    patch
        .lines()
        .map(|line| if is_body_line(line) { format!("{line}\r\n") } else { format!("{line}\n") })
        .collect()
}

fn is_body_line(line: &str) -> bool {
    (line.starts_with('-') && !line.starts_with("--- ")) || (line.starts_with('+') && !line.starts_with("+++ "))
}

fn run_git_apply(top: &Path, patch: &str, args: &[&str]) -> Result<(), String> {
    let mut child = git_cli::command(top).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|error| format!("could not start git: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(patch.as_bytes()).map_err(|error| format!("could not send the patch to git: {error}"))?;
    }
    let output = child.wait_with_output().map_err(|error| format!("git failed: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = git_cli::map_output(top, String::from_utf8_lossy(&output.stderr).trim().to_string());
    Err(if stderr.is_empty() { "git apply failed".to_string() } else { stderr })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn crlf_body_keeps_headers_lf() {
        let patch = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,1 +1,1 @@\n-a\n+b\n";
        assert_eq!(with_crlf_body(patch), "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,1 +1,1 @@\n-a\r\n+b\r\n");
    }

    fn git(folder: &Path, args: &[&str]) {
        let status = std::process::Command::new("git").args(args).current_dir(folder).output().unwrap();
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    }

    #[::core::prelude::v1::test]
    fn stages_and_reverts_a_hunk_in_a_crlf_file() {
        let folder = std::env::temp_dir().join(format!("mirai-hunk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "-q"]);
        git(&folder, &["config", "core.autocrlf", "false"]);
        std::fs::write(folder.join("f.txt"), "a\r\nb\r\nc\r\n").unwrap();
        git(&folder, &["add", "."]);
        git(&folder, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]);
        std::fs::write(folder.join("f.txt"), "a\r\nB\r\nc\r\n").unwrap();
        let patch = "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -2,1 +2,1 @@\n-b\n+B\n";
        stage_patch(&folder, patch).unwrap();
        revert_patch(&folder, patch).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("f.txt")).unwrap(), "a\r\nb\r\nc\r\n");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[::core::prelude::v1::test]
    fn stages_and_unstages_one_of_two_added_lines() {
        let folder = std::env::temp_dir().join(format!("mirai-lines-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "-q"]);
        git(&folder, &["config", "core.autocrlf", "false"]);
        std::fs::write(folder.join("f.txt"), "a\nb\n").unwrap();
        git(&folder, &["add", "."]);
        git(&folder, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]);
        std::fs::write(folder.join("f.txt"), "a\nx\ny\nb\n").unwrap();
        stage_lines(&folder, "f.txt", &[1], &[]).unwrap();
        assert_eq!(git_cli::run(&folder, ["show", ":f.txt"]).unwrap(), "a\nx\nb\n");
        unstage_lines(&folder, "f.txt", &[1], &[]).unwrap();
        assert_eq!(git_cli::run(&folder, ["show", ":f.txt"]).unwrap(), "a\nb\n");
        std::fs::write(folder.join("f.txt"), "b\n").unwrap();
        stage_lines(&folder, "f.txt", &[], &[0]).unwrap();
        assert_eq!(git_cli::run(&folder, ["show", ":f.txt"]).unwrap(), "b\n");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
