use super::*;

impl ProjectPanel {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Lets the window say which paths belong to a linked office project, so the menu shows the server items.
    pub fn set_office_probe(&mut self, probe: impl Fn(&Path) -> bool + 'static) {
        self.office_probe = Some(Rc::new(probe));
    }

    pub(crate) fn is_office_linked(&self, path: &Path) -> bool {
        self.office_probe.as_ref().is_some_and(|probe| probe(path))
    }

    pub fn set_root(&mut self, root: impl Into<PathBuf>, cx: &mut Context<Self>) {
        let root: PathBuf = root.into();
        if self.root.as_deref() == Some(root.as_path()) {
            return;
        }
        self.root = Some(root).filter(|folder| folder.is_dir());
        self.expanded.clear();
        self.selected = None;
        self.pending = None;
        self.last_revealed = None;
        self.upload_view = UploadView::Off;
        self.git.clear();
        self.entries.clear();
        self.scroll_after_reload = None;
        self.reload(cx);
        self.refresh_git_status(cx);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(mode) = self.upload_view.mode() {
            self.request_upload_list(mode, cx);
            return;
        }
        self.reload(cx);
        self.refresh_git_status(cx);
        cx.notify();
    }

    /// Same as `reveal`, even when `path` was the last one revealed.
    pub fn reveal_now(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.last_revealed = None;
        self.reveal(path, cx);
    }

    /// Opens the parents of `path` and selects it (the open editor tab changed).
    pub fn reveal(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.last_revealed.as_deref() == Some(path) {
            return;
        }
        self.last_revealed = Some(path.to_path_buf());
        let Some(root) = self.root.clone() else { return };
        if path == root || !path.starts_with(&root) {
            return;
        }
        for parent in path.ancestors().skip(1).take_while(|parent| *parent != root.as_path()) {
            self.expanded.insert(parent.to_path_buf());
        }
        self.selected = Some(path.to_path_buf());
        self.reload(cx);
        self.scroll_to_path(path);
        cx.notify();
    }

    /// The window's answer to `UploadListRequested`. Ignored when the user switched mode meanwhile.
    pub fn show_upload_list(&mut self, mode: UploadMode, groups: Vec<UploadGroup>, cx: &mut Context<Self>) {
        if self.upload_view.mode() == Some(mode) {
            self.upload_view = UploadView::Ready(mode, groups);
            cx.notify();
        }
    }

    /// The mode shown now, so the window can refresh it after an upload.
    pub fn upload_mode(&self) -> Option<UploadMode> {
        self.upload_view.mode()
    }

    /// Back to the normal tree (also when the check failed).
    pub fn close_upload_list(&mut self, cx: &mut Context<Self>) {
        self.upload_view = UploadView::Off;
        self.reload(cx);
        cx.notify();
    }

    /// Asks the window for this mode's list again.
    pub fn request_upload_list(&mut self, mode: UploadMode, cx: &mut Context<Self>) {
        self.upload_view = UploadView::Loading(mode);
        self.upload_progress.clear();
        cx.emit(ProjectPanelEvent::UploadListRequested(mode));
        cx.notify();
    }

    pub(super) fn toggle_upload_list(&mut self, mode: UploadMode, cx: &mut Context<Self>) {
        if self.upload_view.mode() == Some(mode) {
            self.close_upload_list(cx);
        } else {
            self.request_upload_list(mode, cx);
        }
    }

    /// Header buttons: inside the selected folder, next to the selected file, else at the root (like VS Code).
    pub(super) fn start_new_in_selected(&mut self, is_dir: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        let target = match &self.selected {
            Some(selected) if selected.is_dir() => selected.clone(),
            Some(selected) => selected.parent().map(Path::to_path_buf).unwrap_or(root),
            None => root,
        };
        self.start_new(is_dir, &target, window, cx);
    }
}
