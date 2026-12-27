//! A GitHub Desktop style git panel for the folder the file tree shows.

mod actions;
mod atomic_write;
mod branch_merge;
mod branch_view;
mod change_tree;
mod changes_view;
mod commit_card_resize;
mod conflict_banner;
mod conflict_prompt;
pub mod conflicts;
mod dialogs;
mod file_history;
pub mod git_assist;
mod git_cli;
pub mod git_graph;
mod git_network;
mod git_ops;
mod git_timeout;
pub mod git_patch;
pub mod hunk_patch;
mod history_view;
mod panel_pieces;
pub mod github_issues;
mod quick_commit;
pub mod thread_ship;
mod sections;
mod status_style;
mod top_bar;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::*;
use office::side_by_side::SideRow;
use ui::kit::shell::icon_button::small_icon_button;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use git_cli::{Commit, LineCounts};
use git_ops::RepoSnapshot;

pub use git_graph::GitGraph;
/// `git fetch --prune` in the repository holding the folder, for automatic fetching.
pub use git_ops::fetch as fetch_repository;
pub use quick_commit::{ChangedEntry, add_worktree, status_badge_for};
/// Notes which branch a new worktree's branch was made from (read back by the branch reviews).
pub use git_core::branch::record_base as record_worktree_base;

const POLL_INTERVAL: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub enum GitPanelEvent {
    /// One line for the status bar and toast: an error or a result.
    Notice(String),
    OpenFile(PathBuf),
    /// A commit from the quick commit drawer went through.
    Committed { pushed: bool },
    /// A conflicted file was clicked: open the three-column resolver.
    OpenConflict { top: PathBuf, path: String },
    ShowDiff { title: String, rows: Vec<SideRow> },
    /// Start a worker task that resolves these conflicted files (paths relative to `folder`).
    ResolveConflicts { folder: PathBuf, files: Vec<String>, prompt: String },
    /// Open a terminal tab in this folder so the user can sign in.
    OpenTerminal { folder: PathBuf },
    /// Open the Git tab (branches and commit graph) in the editor area.
    OpenGraph,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GitTab {
    Changes,
    History,
    Branch,
}

pub struct GitPanel {
    root: Option<PathBuf>,
    snapshot: Option<RepoSnapshot>,
    loaded: bool,
    tab: GitTab,
    visible: bool,
    busy: bool,
    busy_label: &'static str,
    login_notice: Option<String>,
    refreshing: bool,
    selected_path: Option<String>,
    commits: Vec<Commit>,
    selected_commit: Option<Commit>,
    commit_files: Vec<(String, LineCounts)>,
    history_loaded: bool,
    /// The Branch tab: this branch's commits and files against its base.
    branch: branch_view::BranchReview,
    /// One file's commits, when the History tab is showing a file's history.
    file_history: Option<file_history::FileHistory>,
    commit_files_loading: bool,
    last_commit_summary: Option<String>,
    summary: Entity<InputState>,
    description: Entity<TextareaState>,
    files_scroll: UniformListScrollHandle,
    history_scroll: UniformListScrollHandle,
    refresh_task: Option<Task<()>>,
    staged_count: usize,
    change_rows: Vec<change_tree::ChangeRow>,
    collapsed_sections: Vec<change_tree::Section>,
    /// Grows with the time one status read takes, so a huge repo is not polled back to back.
    poll_interval: Duration,
    _subscriptions: Vec<Subscription>,
    _poll_task: Task<()>,
}

impl EventEmitter<GitPanelEvent> for GitPanel {}

impl GitPanel {
    pub fn new(root: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let summary = cx.new(|cx| InputState::new(window, cx).placeholder("Summary (required)"));
        let description = cx.new(|cx| TextareaState::new(window, cx).rows(3).placeholder("Description"));
        let subscription = cx.subscribe(&summary, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let poll_task = cx.spawn(async move |this, cx| {
            loop {
                let wait = this.read_with(cx, |panel, _| panel.poll_interval).unwrap_or(POLL_INTERVAL);
                cx.background_executor().timer(wait).await;
                if this.update(cx, |panel, cx| panel.refresh_when_visible(cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            root: root.filter(|folder| folder.is_dir()),
            snapshot: None,
            loaded: false,
            tab: GitTab::Changes,
            visible: false,
            busy: false,
            busy_label: "",
            login_notice: None,
            refreshing: false,
            selected_path: None,
            commits: Vec::new(),
            selected_commit: None,
            commit_files: Vec::new(),
            history_loaded: false,
            branch: Default::default(),
            file_history: None,
            commit_files_loading: false,
            last_commit_summary: None,
            summary,
            description,
            files_scroll: UniformListScrollHandle::new(),
            history_scroll: UniformListScrollHandle::new(),
            refresh_task: None,
            staged_count: 0,
            change_rows: Vec::new(),
            collapsed_sections: Vec::new(),
            poll_interval: POLL_INTERVAL,
            _subscriptions: vec![subscription],
            _poll_task: poll_task,
        }
    }

    pub fn set_root(&mut self, root: impl Into<PathBuf>, cx: &mut Context<Self>) {
        let root: PathBuf = root.into();
        if self.root.as_deref() == Some(root.as_path()) {
            return;
        }
        self.root = Some(root).filter(|folder| folder.is_dir());
        self.snapshot = None;
        self.loaded = false;
        self.selected_path = None;
        self.commits.clear();
        self.selected_commit = None;
        self.commit_files.clear();
        self.history_loaded = false;
        self.branch = Default::default();
        self.file_history = None;
        self.last_commit_summary = None;
        self.refresh_task = None;
        self.refreshing = false;
        self.refresh_when_visible(cx);
        cx.notify();
    }

    /// The window says whether the Git tab is on screen; polling runs only then.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if visible {
            self.refresh(cx);
        }
    }

    fn refresh_when_visible(&mut self, cx: &mut Context<Self>) {
        if self.visible {
            self.refresh(cx);
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.refreshing || self.busy {
            return;
        }
        let Some(root) = self.root.clone() else { return };
        self.refreshing = true;
        let with_history = self.tab == GitTab::History;
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            let looked_at = root.clone();
            let started = Instant::now();
            let snapshot = cx.background_executor().spawn(async move { git_ops::read_snapshot(&root, with_history) }).await;
            let took = started.elapsed();
            let _ = this.update(cx, |panel, cx| {
                panel.poll_interval = POLL_INTERVAL.max(took * 4);
                panel.apply_snapshot(&looked_at, snapshot, cx)
            });
        }));
    }

    fn apply_snapshot(&mut self, looked_at: &Path, mut snapshot: Option<RepoSnapshot>, cx: &mut Context<Self>) {
        self.refreshing = false;
        if self.root.as_deref() != Some(looked_at) {
            return;
        }
        let commits = snapshot.as_mut().and_then(|snapshot| snapshot.commits.take());
        let changed = !self.loaded || self.snapshot != snapshot || commits.as_ref().is_some_and(|commits| *commits != self.commits);
        self.loaded = true;
        if changed {
            self.staged_count = snapshot.as_ref().map_or(0, |snapshot| snapshot.status.files.iter().filter(|file| file.is_staged()).count());
        }
        self.snapshot = snapshot;
        if changed {
            self.rebuild_change_rows();
        }
        if let Some(commits) = commits {
            self.commits = commits;
            if !self.history_loaded {
                self.history_loaded = true;
                cx.notify();
            }
        }
        if changed {
            if self.tab == GitTab::Branch {
                self.load_branch_review(cx);
            }
            cx.notify();
        }
    }

    pub fn changed_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |snapshot| snapshot.status.files.len())
    }

    pub fn repo_top(&self) -> Option<PathBuf> {
        self.top()
    }

    fn top(&self) -> Option<PathBuf> {
        self.snapshot.as_ref().map(|snapshot| snapshot.top.clone())
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let graph_button = self.snapshot.is_some().then(|| {
            small_icon_button("git-open-graph", "commit", cx)
                .tooltip("Open the Git tab: branches and commit graph")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(GitPanelEvent::OpenGraph)))
        });
        panel_pieces::side_header("Git", cx).children(graph_button)
    }

    fn render_not_a_repo(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let init = Button::new("git-init")
            .primary()
            .h(panel_pieces::CONTROL_HEIGHT)
            .label("Initialise git here")
            .disabled(self.busy)
            .on_click(cx.listener(|this, _, window, cx| this.init_repository(window, cx)));
        panel_pieces::state_note("folder", "Not a git repository. Initialise it to commit and sync.", Some(init.into_any_element()), cx)
    }
}

impl Render for GitPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex().size_full().bg(theme::palette(cx).panel).child(self.render_header(cx));
        if self.root.is_none() {
            return root.child(panel_pieces::state_note("folder", "Open a thread in a project folder to use git.", None, cx)).into_any_element();
        }
        if !self.loaded {
            return root.child(panel_pieces::loading_note("Reading the repository…", cx)).into_any_element();
        }
        if self.snapshot.is_none() {
            return root.child(div().flex_1().min_h_0().child(self.render_not_a_repo(cx))).into_any_element();
        }
        // Like Zed, the branch bar sits at the bottom, above the commit box (Changes draws it there).
        let body = match self.tab {
            GitTab::Changes => self.render_changes(cx).into_any_element(),
            GitTab::History => v_flex().size_full().child(div().flex_1().min_h_0().child(self.render_history(cx))).child(self.render_top_bar(cx)).into_any_element(),
            GitTab::Branch => v_flex().size_full().child(div().flex_1().min_h_0().child(self.render_branch(cx))).child(self.render_top_bar(cx)).into_any_element(),
        };
        root.child(self.render_tabs(cx)).child(div().flex_1().min_h_0().child(body)).into_any_element()
    }
}
