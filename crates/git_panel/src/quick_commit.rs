//! What the window's commit drawer and "new worktree" button need from git.

use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::git_cli::{self, ChangedFile};
use crate::git_ops::{self, OperationResult};
use crate::status_style::{StatusStyle, status_badge, status_style};
use crate::{GitPanel, GitPanelEvent};

#[derive(Clone)]
pub struct ChangedEntry {
    pub path: String,
    letter: &'static str,
    color: Hsla,
    meaning: &'static str,
}

pub fn status_badge_for(entry: &ChangedEntry) -> impl IntoElement + use<> {
    status_badge(&StatusStyle { letter: entry.letter, color: entry.color, meaning: entry.meaning })
}

/// Adds `<project>/../<project name>-wt-<branch>` as a worktree on a new branch. Blocking: run it off the UI thread.
pub fn add_worktree(project: &Path, branch: &str) -> Result<PathBuf, String> {
    let branch = branch.trim();
    git_cli::run(project, ["check-ref-format", "--branch", branch]).map_err(|_| format!("\"{branch}\" is not a valid branch name"))?;
    let parent = project.parent().ok_or("the project has no parent folder")?;
    let project_name = project.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = parent.join(format!("{project_name}-wt-{}", branch.replace(['/', '\\'], "-")));
    let folder_text = folder.to_string_lossy().into_owned();
    let base = git_core::branch::current_branch(project);
    git_cli::run(project, ["worktree", "add", folder_text.as_str(), "-b", branch])?;
    if let Some(base) = base {
        // Review's "Whole branch" and the Branch tab compare against it; failing to note it changes nothing else.
        let _ = git_core::branch::record_base(project, branch, &base);
    }
    Ok(folder)
}

fn commit_selected_files(top: PathBuf, paths: Vec<String>, skipped_staged: Vec<String>, message: String, push_after: Option<(String, bool)>) -> OperationResult {
    let (summary, description) = message.split_once('\n').unwrap_or((message.as_str(), ""));
    if !skipped_staged.is_empty() {
        git_ops::unstage(&top, &skipped_staged)?;
    }
    git_ops::stage(&top, &paths)?;
    let committed = git_ops::commit(&top, summary.trim(), description)?;
    match push_after {
        Some((branch, has_upstream)) => git_ops::push(&top, &branch, has_upstream).map(|pushed| format!("{committed}. {pushed}")),
        None => Ok(committed),
    }
}

impl GitPanel {
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn changed_entries(&self, cx: &App) -> Vec<ChangedEntry> {
        let files = self.snapshot.as_ref().map(|snapshot| snapshot.status.files.as_slice()).unwrap_or_default();
        files
            .iter()
            .map(|file| {
                let style = status_style(file, cx);
                ChangedEntry { path: file.path.clone(), letter: style.letter, color: style.color, meaning: style.meaning }
            })
            .collect()
    }

    pub fn show_diff_for(&mut self, path: &str, cx: &mut Context<Self>) {
        let file = self.snapshot.as_ref().and_then(|snapshot| snapshot.status.files.iter().find(|file| file.path == path)).cloned();
        if let Some(file) = file {
            self.show_working_diff(file, cx);
        }
    }

    /// Commits only `paths`, then optionally pushes. Emits `Committed` on success.
    pub fn commit_selected(&mut self, paths: Vec<String>, message: String, push: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = &self.snapshot else { return };
        if message.trim().is_empty() {
            cx.emit(GitPanelEvent::Notice("Write a commit message first".into()));
            return;
        }
        if paths.is_empty() {
            cx.emit(GitPanelEvent::Notice("Tick at least one file to commit".into()));
            return;
        }
        let top = snapshot.top.clone();
        let branch = snapshot.status.branch.name.clone();
        let has_upstream = snapshot.status.branch.upstream.is_some();
        let skipped_staged = staged_paths_not_in(&snapshot.status.files, &paths);
        let paths = with_original_paths(&snapshot.status.files, paths);
        let push_after = push.then_some((branch, has_upstream));
        let after_success: fn(&mut GitPanel, &mut Window, &mut Context<GitPanel>) = if push {
            |panel, _, cx| {
                panel.last_commit_summary = None;
                cx.emit(GitPanelEvent::Committed { pushed: true });
            }
        } else {
            |panel, _, cx| {
                panel.last_commit_summary = None;
                cx.emit(GitPanelEvent::Committed { pushed: false });
            }
        };
        self.run_operation(move || commit_selected_files(top, paths, skipped_staged, message, push_after), Some(after_success), window, cx);
    }
}

/// Staged files the user did not tick, with rename origins: they must not land in this commit.
fn staged_paths_not_in(files: &[ChangedFile], ticked: &[String]) -> Vec<String> {
    let skipped = files.iter().filter(|file| file.is_staged() && !ticked.contains(&file.path));
    skipped.flat_map(|file| std::iter::once(file.path.clone()).chain(file.original_path.clone())).collect()
}

fn with_original_paths(files: &[ChangedFile], mut paths: Vec<String>) -> Vec<String> {
    let originals: Vec<String> = files.iter().filter(|file| paths.contains(&file.path)).filter_map(|file| file.original_path.clone()).collect();
    paths.extend(originals);
    paths
}
