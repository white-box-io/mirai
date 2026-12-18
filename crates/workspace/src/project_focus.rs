//! One project at a time. The editor's file tabs, the chat's thread tabs and the bottom terminals show only what
//! belongs to the open project, and each project remembers its last thread, file and terminal, so switching project (title bar switcher,
//! a thread from another project) swaps the whole window without a new window like VS Code.

use std::path::{Path, PathBuf};

use gpui_kit::*;

use crate::MiraiWindow;
use crate::new_terminal_tab::is_new_terminal_tab;

/// Lower case with forward slashes and no trailing slash, so Windows paths compare as the same folder.
pub(crate) fn normalize_folder(folder: &str) -> String {
    folder.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// True when the thread folder is the project folder or inside it (a worktree under the project counts).
fn folder_holds(project_folder: &str, thread_folder: &str) -> bool {
    let project = normalize_folder(project_folder);
    let thread = normalize_folder(thread_folder);
    thread == project || thread.starts_with(&format!("{project}/"))
}

/// True when `path` is `folder` or inside it.
fn is_inside(path: &str, folder: &str) -> bool {
    !folder.is_empty() && (path == folder || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/')))
}

/// The project a path belongs to: the deepest known project folder that holds it.
fn owner<'a>(path: &str, folders: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    folders.filter(|folder| is_inside(path, folder)).max_by_key(|folder| folder.len())
}

/// Per-project memory and the known project folders.
#[derive(Default)]
pub(crate) struct ProjectFocus {
    /// Every project folder of every workspace, normalized. Not just the shown workspace's: a file of a
    /// project in another workspace would otherwise count as the open project's after a workspace switch.
    folders: Vec<String>,
    /// Hub revision the folder list was read at.
    refreshed_revision: Option<u64>,
    /// Normalized project folder → the thread open there last.
    last_thread: std::collections::HashMap<String, String>,
    /// Normalized project folder → the file in front there last.
    last_file: std::collections::HashMap<String, PathBuf>,
    /// Normalized project folder → the bottom terminal shown there last.
    pub last_terminal: std::collections::HashMap<String, u32>,
    /// Workspace name → the project folder open there last, so switching back to a workspace returns to it.
    pub last_project_in_workspace: std::collections::HashMap<String, String>,
    /// The project folder a deferred root switch is waiting to apply.
    pub root_switch_pending: Option<String>,
    /// The open project has no file tab yet: the editor shows its empty state, not another project's file.
    pub editor_blank: bool,
}

impl MiraiWindow {
    fn refresh_project_folders(&mut self, force: bool) {
        let revision = self.hub.revision();
        if !force && self.project_focus.refreshed_revision == Some(revision) {
            return;
        }
        let folders: Vec<String> = self.hub.read().all_project_groups().into_iter().map(|group| normalize_folder(&group.folder)).collect();
        self.project_focus.folders = folders;
        self.project_focus.refreshed_revision = Some(revision);
    }

    /// A file belongs to the open project when the open project is the deepest project folder holding it,
    /// or when no known project holds it.
    pub(crate) fn path_in_open_project(&self, path: &Path) -> bool {
        let path = normalize_folder(&path.to_string_lossy());
        let root = normalize_folder(&self.project_root);
        match owner(&path, self.project_focus.folders.iter().chain(std::iter::once(&root))) {
            None => true,
            Some(folder) => *folder == root,
        }
    }

    /// A thread belongs to the open project when its folder is the open project (no folder: everywhere).
    pub(crate) fn thread_in_open_project(&self, thread_id: &str) -> bool {
        if is_new_terminal_tab(thread_id) {
            return true;
        }
        let folder = match self.terminal_threads.find(thread_id) {
            Some(terminal) => terminal.folder.clone(),
            None => self.hub.read().thread(thread_id).map(|thread| thread.cwd.clone()).unwrap_or_default(),
        };
        folder.is_empty() || normalize_folder(&folder) == normalize_folder(&self.project_root)
    }

    /// The thread tabs the chat panel shows: the open project's.
    pub(crate) fn shown_thread_tabs(&self) -> Vec<String> {
        self.thread_tabs.iter().filter(|id| self.thread_in_open_project(id)).cloned().collect()
    }

    pub(crate) fn remembered_thread_in(&self, hub: &hub::Hub, folder: &str) -> Option<String> {
        let id = self.project_focus.last_thread.get(&normalize_folder(folder))?;
        let alive_here = self.thread_folder(hub, id).is_some_and(|thread_folder| folder_holds(folder, &thread_folder));
        alive_here.then(|| id.clone())
    }

    /// The folder of a live chat or terminal thread.
    fn thread_folder(&self, hub: &hub::Hub, thread_id: &str) -> Option<String> {
        if let Some(terminal) = self.terminal_threads.find(thread_id) {
            return Some(terminal.folder.clone());
        }
        hub.thread(thread_id).filter(|thread| !thread.archived).map(|thread| thread.cwd.clone())
    }

    /// Keeps the open thread as the project's last one. Called every frame; writes only on change.
    /// While a root switch is pending the open thread already belongs to the next project, so nothing is kept.
    pub(crate) fn remember_project_thread(&mut self) {
        let Some(thread_id) = self.selected_thread.clone() else { return };
        if is_new_terminal_tab(&thread_id) || self.project_focus.root_switch_pending.is_some() {
            return;
        }
        let belongs_here = {
            let hub = self.hub.read();
            self.thread_folder(&hub, &thread_id).is_some_and(|thread_folder| folder_holds(&self.project_root, &thread_folder))
        };
        if !belongs_here {
            return;
        }
        let key = normalize_folder(&self.project_root);
        if self.project_focus.last_thread.get(&key) != Some(&thread_id) {
            self.project_focus.last_thread.insert(key, thread_id);
        }
    }

    /// Before the project changes: the file in front is kept as the old project's.
    pub(crate) fn leave_project(&mut self, cx: &mut Context<Self>) {
        self.refresh_project_folders(false);
        if self.project_focus.editor_blank {
            return;
        }
        let pane = self.editor_pane.read(cx);
        if let Some(file) = pane.files().get(pane.active_index()) {
            let path = file.path().to_path_buf();
            if self.path_in_open_project(&path) {
                self.project_focus.last_file.insert(normalize_folder(&self.project_root), path);
            }
        }
    }

    /// After the project changed: its last file comes to the front, else its first open file, else the empty editor.
    pub(crate) fn enter_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_project_folders(true);
        let remembered = self.project_focus.last_file.get(&normalize_folder(&self.project_root)).cloned();
        let index = {
            let files = self.editor_pane.read(cx).files();
            remembered
                .and_then(|path| files.iter().position(|file| file.path() == path.as_path()))
                .or_else(|| files.iter().position(|file| self.path_in_open_project(file.path())))
        };
        match index {
            Some(index) => {
                self.project_focus.editor_blank = false;
                self.editor_pane.update(cx, |pane, cx| pane.set_active(index, window, cx));
            }
            None => self.project_focus.editor_blank = self.editor_pane.read(cx).has_files(),
        }
    }

    /// Every frame: keeps the project list fresh enough for the tab filters.
    pub(crate) fn tick_project_focus(&mut self) {
        self.refresh_project_folders(false);
        self.remember_project_thread();
    }
}

#[cfg(test)]
mod tests {
    use super::{is_inside, normalize_folder, owner};

    #[test]
    fn windows_folders_compare_the_same() {
        assert_eq!(normalize_folder("F:\\Code\\Mirai\\"), "f:/code/mirai");
        assert!(is_inside("f:/code/mirai/src/main.rs", "f:/code/mirai"));
        assert!(!is_inside("f:/code/mirai-old/a.rs", "f:/code/mirai"));
    }

    #[test]
    fn the_deepest_project_owns_a_file() {
        let folders = vec!["f:/code".to_string(), "f:/code/mirai".to_string()];
        assert_eq!(owner("f:/code/mirai/a.rs", folders.iter()), Some(&folders[1]));
        assert_eq!(owner("f:/code/other/a.rs", folders.iter()), Some(&folders[0]));
        assert_eq!(owner("d:/notes.md", folders.iter()), None);
    }
}
