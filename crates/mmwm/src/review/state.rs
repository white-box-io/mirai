//! What Review keeps: the picked file and its diff, the git facts (both read in the background, never while
//! drawing), the blocks kept or undone, the note being written, and the last commit or pull request.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use agent::changes::FileChange;
use git_panel::thread_ship::{self, RepoFacts};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use office::side_by_side::{RowKind, SideRow};

use super::blocks::{DiffBlock, DiffRow, blocks_of, rows_from_change};
use super::diff_lines::numbered;
use crate::MmwmWindow;
use crate::data::shown::ChangeRow;
use crate::window::regions::Region;

/// Git facts older than this are read again when the page draws.
const FACTS_FRESH_FOR: Duration = Duration::from_secs(8);

/// Which diff: the thread's folder, the file, and what moves when the file changed again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffKey {
    pub folder: String,
    pub path: String,
    pub stamp: (usize, usize, usize, u32),
    /// Whole branch: the base the file is compared with, instead of HEAD.
    pub base: Option<String>,
}

/// Whole branch: every file the branch changed since it left its base, committed or not.
pub struct BranchScope {
    pub base: String,
    pub files: Vec<ChangeRow>,
}

/// Reads the branch's files. Paths are full paths, so the diff and the notes find them from any folder.
fn read_branch(folder: &str) -> BranchScope {
    let Some(top) = thread_ship::repo_top(Path::new(folder)) else { return BranchScope { base: String::new(), files: Vec::new() } };
    let base = git_core::branch::default_base(&top);
    let top_text = top.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string();
    let files = git_core::branch::branch_files(&top, &base)
        .unwrap_or_default()
        .into_iter()
        .map(|file| ChangeRow {
            file_name: file.path.rsplit('/').next().unwrap_or(&file.path).to_string(),
            path: format!("{top_text}/{}", file.path),
            added: file.added as usize,
            removed: file.removed as usize,
        })
        .collect();
    BranchScope { base, files }
}

/// A file's rows as git (or the agent) has them now.
pub struct LoadedDiff {
    pub key: DiffKey,
    /// The repo and the path in it; None when a block cannot be undone.
    pub repo: Option<(PathBuf, String)>,
    pub rows: Vec<SideRow>,
    pub blocks: Vec<DiffBlock>,
}

/// A block you took out of the file, with the patch that puts it back.
#[derive(Clone, Debug, PartialEq)]
pub struct UndoneBlock {
    pub path: String,
    pub top: PathBuf,
    pub patch: String,
    pub line: usize,
    pub name: String,
}

/// A line picked for a note: file, line number, the line's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteTarget {
    pub path: String,
    pub line: usize,
    pub excerpt: String,
}

pub struct ReviewState {
    pub picked: Option<String>,
    pub side_by_side: bool,
    /// Files you have opened, with the size of their diff then: a new edit makes them unread again.
    pub read: HashSet<(String, usize, usize)>,
    pub diff: Option<Rc<LoadedDiff>>,
    diff_loading: Option<DiffKey>,
    /// Goes up to read the shown diff again.
    pub reloads: u32,
    pub rows: Vec<DiffRow>,
    pub list: ListState,
    /// Patches of the blocks you marked as kept.
    pub kept: HashSet<String>,
    pub undone: Vec<UndoneBlock>,
    pub line_note: Entity<InputState>,
    pub noting: Option<NoteTarget>,
    pub commit_message: Entity<InputState>,
    /// A commit was made: its message leaves the field on the next draw.
    pub clear_message: bool,
    /// (folder, read at, facts).
    facts: Option<(String, Instant, RepoFacts)>,
    facts_loading: Option<String>,
    /// "Committing", "Pushing"... while a git step runs.
    pub busy: Option<&'static str>,
    pub result: Option<Result<String, String>>,
    /// The file list shows every file the branch changed, not only this thread's.
    pub whole_branch: bool,
    /// (folder, read at, the branch's files).
    branch: Option<(String, Instant, Rc<BranchScope>)>,
    branch_loading: Option<String>,
    _subscription: Subscription,
}

/// The file's path from the repo's top, with forward slashes.
fn path_in_repo(top: &Path, folder: &str, path: &str) -> String {
    let clean = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_string();
    let absolute = if Path::new(path).is_absolute() { clean(path) } else { format!("{}/{}", clean(folder), clean(path)) };
    let top = clean(&top.to_string_lossy());
    let inside = absolute.get(..top.len()).is_some_and(|start| start.eq_ignore_ascii_case(&top));
    if inside { absolute[top.len()..].trim_start_matches('/').to_string() } else { clean(path) }
}

fn load_diff(key: DiffKey, change: FileChange) -> LoadedDiff {
    if let (Some(base), Some(top)) = (key.base.clone(), thread_ship::repo_top(Path::new(&key.folder))) {
        // Against the base nothing can be undone block by block: the block may already be committed.
        let path = path_in_repo(&top, &key.folder, &key.path);
        let (old, new) = git_core::branch::branch_file_texts(&top, &base, &path).unwrap_or_default();
        let rows = office::side_by_side::align_lines(&old, &new);
        let blocks = blocks_of(&rows);
        return LoadedDiff { key, repo: None, rows, blocks };
    }
    if let Some(top) = thread_ship::repo_top(Path::new(&key.folder)) {
        let path = path_in_repo(&top, &key.folder, &key.path);
        let rows = git_panel::git_patch::working_rows(&top, &path);
        if rows.iter().any(|row| row.kind != RowKind::Same) {
            let blocks = blocks_of(&rows);
            return LoadedDiff { key, repo: Some((top, path)), rows, blocks };
        }
    }
    let on_disk = std::fs::read_to_string(Path::new(&key.folder).join(&key.path)).ok();
    let rows = rows_from_change(numbered(&change.lines, on_disk.as_deref()));
    let blocks = blocks_of(&rows);
    LoadedDiff { key, repo: None, rows, blocks }
}

impl ReviewState {
    pub fn new(side_by_side: bool, window: &mut Window, cx: &mut Context<MmwmWindow>) -> Self {
        let line_note = cx.new(|cx| InputState::new(window, cx).placeholder("Your note on this line"));
        let subscription = cx.subscribe_in(&line_note, window, |this, _, event: &InputEvent, window, cx| {
            if let (InputEvent::PressEnter { .. }, Some(thread_id)) = (event, this.page().thread_id().map(String::from)) {
                this.add_line_note(thread_id, window, cx);
            }
        });
        Self {
            picked: None,
            side_by_side,
            read: HashSet::new(),
            diff: None,
            diff_loading: None,
            reloads: 0,
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            kept: HashSet::new(),
            undone: Vec::new(),
            line_note,
            noting: None,
            commit_message: cx.new(|cx| InputState::new(window, cx).placeholder("Commit message")),
            clear_message: false,
            facts: None,
            facts_loading: None,
            busy: None,
            result: None,
            whole_branch: false,
            branch: None,
            branch_loading: None,
            _subscription: subscription,
        }
    }

    /// The branch's files for this folder, once read.
    pub fn branch_scope(&self, folder: &str) -> Option<Rc<BranchScope>> {
        self.branch.as_ref().filter(|(read, _, _)| read == folder).map(|(_, _, scope)| scope.clone())
    }

    pub fn facts(&self, folder: &str) -> Option<&RepoFacts> {
        self.facts.as_ref().filter(|(read, _, _)| read == folder).map(|(_, _, facts)| facts)
    }

    /// After a git step the facts are read again on the next draw.
    pub fn forget_facts(&mut self) {
        self.facts = None;
        self.branch = None;
    }

    /// Another thread: nothing of the old one stays.
    pub fn reset(&mut self) {
        self.picked = None;
        self.noting = None;
        self.result = None;
        self.diff = None;
        self.branch = None;
        self.read.clear();
        self.kept.clear();
        self.undone.clear();
    }

    /// The list's rows; the scroll position stays when they change.
    pub fn show_rows(&mut self, rows: Vec<DiffRow>) {
        if rows == self.rows {
            return;
        }
        let top = self.list.logical_scroll_top();
        self.list.reset(rows.len());
        if top.item_ix < rows.len() {
            self.list.scroll_to(top);
        }
        self.rows = rows;
    }
}

impl MmwmWindow {
    /// Reads the git facts again when they are missing or old. Called while drawing; the read is in the background.
    pub(super) fn load_facts(&mut self, folder: &str, cx: &mut Context<Self>) {
        let review = &mut self.review;
        let stale = review.facts.as_ref().is_none_or(|(read, at, _)| read != folder || at.elapsed() > FACTS_FRESH_FOR);
        if !stale || review.facts_loading.as_deref() == Some(folder) {
            return;
        }
        review.facts_loading = Some(folder.to_string());
        let folder = folder.to_string();
        cx.spawn(async move |this, cx| {
            let read_folder = folder.clone();
            let facts = cx.background_executor().spawn(async move { thread_ship::repo_facts(Path::new(&read_folder)) }).await;
            let _ = this.update(cx, |this, cx| {
                this.review.facts_loading = None;
                this.review.facts = Some((folder, Instant::now(), facts));
                this.redraw(Region::Page, cx);
            });
        })
        .detach();
    }

    /// Reads the branch's files again when they are missing or old, like the git facts. Called while drawing.
    pub(super) fn load_branch(&mut self, folder: &str, cx: &mut Context<Self>) {
        let review = &mut self.review;
        let stale = review.branch.as_ref().is_none_or(|(read, at, _)| read != folder || at.elapsed() > FACTS_FRESH_FOR);
        if !stale || review.branch_loading.as_deref() == Some(folder) {
            return;
        }
        review.branch_loading = Some(folder.to_string());
        let folder = folder.to_string();
        cx.spawn(async move |this, cx| {
            let read_folder = folder.clone();
            let scope = cx.background_executor().spawn(async move { read_branch(&read_folder) }).await;
            let _ = this.update(cx, |this, cx| {
                this.review.branch_loading = None;
                this.review.branch = Some((folder, Instant::now(), Rc::new(scope)));
                this.redraw(Region::Page, cx);
            });
        })
        .detach();
    }

    /// Reads the picked file's diff when another one is loaded. The old one stays until the new one is there.
    pub(super) fn load_diff(&mut self, key: DiffKey, change: impl FnOnce() -> Option<FileChange>, cx: &mut Context<Self>) {
        let loaded = self.review.diff.as_ref().is_some_and(|diff| diff.key == key);
        if loaded || self.review.diff_loading.as_ref() == Some(&key) {
            return;
        }
        let Some(change) = change() else { return };
        self.review.diff_loading = Some(key.clone());
        cx.spawn(async move |this, cx| {
            let wanted = key.clone();
            let diff = cx.background_executor().spawn(async move { load_diff(key, change) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.review.diff_loading.as_ref() != Some(&wanted) {
                    return;
                }
                this.review.diff_loading = None;
                this.review.diff = Some(Rc::new(diff));
                this.redraw(Region::Page, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::path_in_repo;
    use std::path::Path;

    #[::core::prelude::v1::test]
    fn paths_are_taken_from_the_repo_top() {
        assert_eq!(path_in_repo(Path::new("C:/work/app"), "C:\\work\\app\\web", "src\\a.ts"), "web/src/a.ts");
        assert_eq!(path_in_repo(Path::new("C:/work/app"), "c:\\work\\app", "C:\\work\\app\\b.rs"), "b.rs");
        assert_eq!(path_in_repo(Path::new("C:/work/app"), "D:\\x", "D:\\x\\b.rs"), "D:/x/b.rs");
    }
}
