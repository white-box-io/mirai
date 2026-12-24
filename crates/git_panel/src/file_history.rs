//! One file's history in the History tab (opened from the file tree or an editor tab), and cherry-pick of a commit.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::git_cli::Commit;
use crate::{GitPanel, GitPanelEvent, GitTab, git_ops};

/// The commits that changed one file, newest first.
pub(crate) struct FileHistory {
    /// Path inside the repository, with `/`.
    pub path: String,
    pub commits: Vec<Commit>,
    pub loading: bool,
}

fn repo_relative(file: &Path, top: &Path) -> Option<String> {
    file.strip_prefix(top).ok().map(|path| path.to_string_lossy().replace('\\', "/"))
}

impl GitPanel {
    /// Shows the History tab with only the commits that changed `file`.
    pub fn show_file_history(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let Some(top) = self.top() else {
            cx.emit(GitPanelEvent::Notice("File history needs the file to be in a git repository.".into()));
            return;
        };
        let Some(path) = repo_relative(&file, &top) else {
            cx.emit(GitPanelEvent::Notice("That file is outside this repository.".into()));
            return;
        };
        self.tab = GitTab::History;
        self.selected_commit = None;
        self.file_history = Some(FileHistory { path: path.clone(), commits: Vec::new(), loading: true });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let wanted = path.clone();
            let commits = cx.background_executor().spawn(async move { git_ops::read_file_history(&top, &path) }).await;
            let _ = this.update(cx, |panel, cx| {
                if let Some(history) = panel.file_history.as_mut().filter(|history| history.path == wanted) {
                    history.commits = commits;
                    history.loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn close_file_history(&mut self, cx: &mut Context<Self>) {
        self.file_history = None;
        cx.notify();
    }

    /// The commits the History tab lists: one file's, or the whole repository's.
    pub(crate) fn listed_commits(&self) -> &[Commit] {
        match &self.file_history {
            Some(history) => &history.commits,
            None => &self.commits,
        }
    }

    /// A commit row was clicked: with a file's history open, show that file's change in the commit.
    pub(crate) fn open_listed_commit(&mut self, commit: Commit, cx: &mut Context<Self>) {
        match self.file_history.as_ref().map(|history| history.path.clone()) {
            Some(path) => self.show_commit_diff(commit, path, cx),
            None => self.select_commit(commit, cx),
        }
    }

    pub(crate) fn render_file_history_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let history = self.file_history.as_ref()?;
        let theme = cx.theme().clone();
        let count = if history.loading { "Loading…".to_string() } else { format!("{} commit{}", history.commits.len(), if history.commits.len() == 1 { "" } else { "s" }) };
        Some(
            h_flex()
                .flex_none()
                .h(theme::sizes::ROW_HEIGHT)
                .px_2()
                .gap_2()
                .items_center()
                .border_b_1()
                .border_color(theme.sidebar_border)
                .child(ui::mirai_icon("commit").small().text_color(theme.muted_foreground))
                .child(div().flex_1().min_w_0().truncate().text_sm().child(history.path.clone()))
                .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(count))
                .child(Button::new("git-file-history-close").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("close")).tooltip("Show every commit").on_click(cx.listener(|this, _, _, cx| this.close_file_history(cx))))
                .into_any_element(),
        )
    }

    /// Applies one commit's change on top of the current branch. A conflict leaves the files to resolve in Changes.
    pub(crate) fn cherry_pick(&mut self, commit: Commit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        self.run_named("Cherry-picking", move || match git_core::branch::cherry_pick(&top, &commit.hash) {
            Ok(()) => Ok(format!("Cherry-picked {} onto the current branch", commit.short_hash)),
            Err(error) if error.starts_with("conflict:") => Ok(format!("Cherry-picking {} hit a conflict: resolve the files in Changes", commit.short_hash)),
            Err(error) => Err(error.lines().next().unwrap_or("git failed").to_string()),
        }, None, window, cx);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn paths_are_relative_to_the_repository() {
        assert_eq!(repo_relative(Path::new("F:/repo/src/a.rs"), Path::new("F:/repo")).as_deref(), Some("src/a.rs"));
        assert_eq!(repo_relative(Path::new("G:/other/a.rs"), Path::new("F:/repo")), None);
    }
}
