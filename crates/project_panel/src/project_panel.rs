//! The file tree of the open project, drawn like Zed's project panel: one flat list, folders first.

mod delete_many;
mod drag_move;
mod edit;
mod file_actions;
mod file_icons;
mod files_exclude;
pub use files_exclude::{ExcludeSnapshot, files_exclude, is_excluded, set_files_exclude};
mod icon_theme_choice;
pub use icon_theme_choice::{ActiveIconTheme, BUILT_IN_ICON_THEME, available_icon_themes, set_icon_theme};
mod file_ops;
mod git_status;
mod menu;
mod tree;
mod type_to_find;
mod upload_view;
mod watch_filter;
mod watcher;
mod wsl_poll;

pub use upload_view::{UploadGroup, UploadMode, UploadProgress};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use edit::{EditKind, PendingEdit};
use file_actions::PanelClipboard;
use git_status::{GitKind, GitStatus};
use menu::MenuTarget;
use tree::{Entry, name_of, visible_entries};
use type_to_find::TypeToFind;
use upload_view::UploadView;
use watcher::FolderWatcher;

const INDENT: Pixels = px(16.);
const TREE_ROW_HEIGHT: Pixels = px(24.);
const ROW_PADDING: Pixels = px(8.);
const NAME_INPUT_HEIGHT: Pixels = px(22.);
const WATCH_INTERVAL: Duration = Duration::from_millis(300);

pub const KEY_CONTEXT: &str = "ProjectPanel";

actions!(
    project_panel,
    [SelectPrevious, SelectNext, CollapseSelected, ExpandSelected, OpenSelected, RenameSelected, DeleteSelected, CopySelected, CutSelected, PasteSelected, DuplicateSelected, CopyPathSelected, CopyRelativePathSelected]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

/// The file tree's shortcuts (Mirai's shortcut check reads these too).
pub fn default_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("up", SelectPrevious, Some(KEY_CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(KEY_CONTEXT)),
        KeyBinding::new("left", CollapseSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("right", ExpandSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("enter", OpenSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("f2", RenameSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("delete", DeleteSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-c", CopySelected, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-x", CutSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-v", PasteSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-d", DuplicateSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-alt-c", CopyPathSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-alt-shift-c", CopyRelativePathSelected, Some(KEY_CONTEXT)),
    ]
}

#[derive(Clone)]
pub enum ProjectPanelEvent {
    OpenFile(PathBuf),
    /// One line for the status bar: an error or a result.
    Notice(String),
    /// Moved to the Recycle Bin: close its tabs.
    PathRemoved(PathBuf),
    PathMoved { from: PathBuf, to: PathBuf },
    FastBackup(PathBuf),
    DownloadFromServer(PathBuf),
    /// Only asks: the window shows the confirm dialog.
    UploadToServer(PathBuf),
    DiffWithServer(PathBuf),
    /// Show this file's commits in the Git view.
    FileHistory(PathBuf),
    /// An upload toggle was turned on: the window builds the list and calls `show_upload_list`.
    UploadListRequested(UploadMode),
    /// Only asks: the window shows the confirm dialog for these files.
    UploadFiles(Vec<PathBuf>),
    /// The server icon: open the drawer that browses and searches the linked server.
    OpenServerBrowser(PathBuf),
    /// ⋯ → Reset panel width: the window puts the tree back to its default width.
    ResetPanelWidth,
    /// Upload without the server-change checks; the window still asks first.
    ForceUpload(PathBuf),
    /// Never list this file or folder for upload again (saved per project).
    KeepLocal(PathBuf),
    /// Two local files side by side: `left` is the one chosen with "Select for Compare".
    CompareFiles { left: PathBuf, right: PathBuf },
}

pub struct ProjectPanel {
    root: Option<PathBuf>,
    entries: Vec<Entry>,
    expanded: HashSet<PathBuf>,
    selected: Option<PathBuf>,
    /// Rows selected with Ctrl or Shift, besides `selected` (the anchor row).
    extra_selected: Vec<PathBuf>,
    scroll: UniformListScrollHandle,
    focus_handle: FocusHandle,
    pending: Option<PendingEdit>,
    clipboard: Option<PanelClipboard>,
    compare_source: Option<PathBuf>,
    git: GitStatus,
    git_task: Option<Task<()>>,
    reload_task: Option<Task<()>>,
    reload_generation: u64,
    scroll_after_reload: Option<PathBuf>,
    watcher: FolderWatcher,
    last_reload: Option<std::time::Instant>,
    last_revealed: Option<PathBuf>,
    office_probe: Option<Rc<dyn Fn(&Path) -> bool>>,
    upload_view: UploadView,
    upload_progress: std::collections::HashMap<PathBuf, UploadProgress>,
    type_to_find: TypeToFind,
    _watch_task: Task<()>,
}

impl EventEmitter<ProjectPanelEvent> for ProjectPanel {}

impl Focusable for ProjectPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ProjectPanel {
    pub fn new(root: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        file_icons::register_icon_font(cx);
        cx.observe_global::<ActiveIconTheme>(|_, cx| cx.notify()).detach();
        let watch_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH_INTERVAL).await;
                if this.update(cx, |panel, cx| panel.refresh_if_changed(cx)).is_err() {
                    break;
                }
            }
        });
        let mut panel = Self {
            root: root.filter(|folder| folder.is_dir()),
            entries: Vec::new(),
            expanded: HashSet::new(),
            selected: None,
            extra_selected: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            pending: None,
            clipboard: None,
            compare_source: None,
            git: GitStatus::new(),
            git_task: None,
            reload_task: None,
            reload_generation: 0,
            scroll_after_reload: None,
            watcher: FolderWatcher::new(),
            last_reload: None,
            last_revealed: None,
            office_probe: None,
            upload_view: UploadView::Off,
            upload_progress: Default::default(),
            type_to_find: TypeToFind::default(),
            _watch_task: watch_task,
        };
        panel.reload(cx);
        panel.refresh_git_status(cx);
        panel
    }

}

mod panel_root;
mod panel_watch;
mod panel_selection;
mod panel_rows;
mod panel_widgets;
use panel_widgets::*;
