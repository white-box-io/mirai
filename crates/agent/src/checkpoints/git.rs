//! Restore points of a git project: a commit under a private ref, built with a private index file.

use anyhow::{Context as _, Result, bail};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{RestorePlan, thread_dir};

fn git(root: &Path, index_file: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(["-c", "user.name=Mirai", "-c", "user.email=mirai@localhost", "-c", "core.autocrlf=false", "-c", "core.safecrlf=false"]);
    command.env("GIT_INDEX_FILE", index_file);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run_git(root: &Path, index_file: &Path, args: &[&str]) -> Result<String> {
    let output = git(root, index_file).args(args).output()?;
    if !output.status.success() {
        bail!("git {}: {}", args.first().copied().unwrap_or_default(), String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn repo_root(folder: &Path) -> Option<PathBuf> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(["rev-parse", "--show-toplevel"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok().filter(|output| output.status.success())?;
    Some(PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()))
}

fn ref_prefix(thread_id: &str) -> String {
    let safe = thread_dir(thread_id).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    format!("refs/mirai/checkpoints/{safe}")
}

fn index_path(thread_id: &str) -> PathBuf {
    thread_dir(thread_id).join("index")
}

pub(super) fn drop_ref(root: &Path, thread_id: &str, turn: usize) {
    let _ = run_git(root, &index_path(thread_id), &["update-ref", "-d", &format!("{}/{turn}", ref_prefix(thread_id))]);
}

/// Starts the thread's index as a copy of the repo's own index: it carries file stat data, so the first
/// `add -A` only hashes changed files instead of the whole tree (minutes on a big repo).
fn seed_index(root: &Path, index_file: &Path) {
    let repo_index = run_git(root, index_file, &["rev-parse", "--absolute-git-dir"]).ok().map(|dir| PathBuf::from(dir.trim()).join("index"));
    let copied = repo_index.is_some_and(|source| source.is_file() && std::fs::copy(source, index_file).is_ok());
    if !copied {
        let _ = run_git(root, index_file, &["read-tree", "HEAD"]);
    }
}

fn tree_of_working_copy(root: &Path, thread_id: &str) -> Result<String> {
    let index_file = index_path(thread_id);
    std::fs::create_dir_all(thread_dir(thread_id))?;
    if !index_file.exists() {
        seed_index(root, &index_file);
    }
    run_git(root, &index_file, &["add", "-A"])?;
    Ok(run_git(root, &index_file, &["write-tree"])?.trim().to_string())
}

pub(super) fn take_in_git(root: &Path, thread_id: &str, turn: usize) -> Result<()> {
    let tree = tree_of_working_copy(root, thread_id)?;
    let index_file = index_path(thread_id);
    let commit = run_git(root, &index_file, &["commit-tree", &tree, "-m", "Mirai checkpoint"])?;
    run_git(root, &index_file, &["update-ref", &format!("{}/{turn}", ref_prefix(thread_id)), commit.trim()])?;
    Ok(())
}

pub(super) fn plan_from_git(root: &Path, thread_id: &str, turn: usize) -> Result<RestorePlan> {
    let now_tree = tree_of_working_copy(root, thread_id)?;
    let snapshot = format!("{}/{turn}", ref_prefix(thread_id));
    let listing = run_git(root, &index_path(thread_id), &["diff-tree", "-r", "-z", "--name-status", "--no-renames", &snapshot, &now_tree])?;
    let mut parts = listing.split('\0').filter(|part| !part.is_empty());
    let mut plan = RestorePlan { changed: Vec::new(), removed: Vec::new() };
    while let (Some(status), Some(path)) = (parts.next(), parts.next()) {
        match status {
            "A" => plan.removed.push(path.to_string()),
            _ => plan.changed.push(path.to_string()),
        }
    }
    Ok(plan)
}

pub(super) fn write_from_git(root: &Path, thread_id: &str, turn: usize, paths: &[String]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let restore_index = thread_dir(thread_id).join("index.restore");
    let _ = std::fs::remove_file(&restore_index);
    run_git(root, &restore_index, &["read-tree", &format!("{}/{turn}", ref_prefix(thread_id))])?;
    let mut checkout = git(root, &restore_index);
    checkout.args(["checkout-index", "-f", "-z", "--stdin"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = checkout.spawn()?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    for path in paths {
        stdin.write_all(path.as_bytes())?;
        stdin.write_all(&[0])?;
    }
    drop(stdin);
    let output = child.wait_with_output()?;
    let _ = std::fs::remove_file(&restore_index);
    if !output.status.success() {
        bail!("git checkout-index: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}
