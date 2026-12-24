use super::*;

impl MiraiWindow {
    pub(crate) fn on_project_panel_event(&mut self, event: &ProjectPanelEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ProjectPanelEvent::OpenFile(path) => self.open_file(path.clone(), window, cx),
            ProjectPanelEvent::Notice(message) => self.show_notice(message.clone(), cx),
            ProjectPanelEvent::PathRemoved(path) => {
                self.editor_pane.update(cx, |pane, cx| pane.close_path(path, cx));
                cx.notify();
            }
            ProjectPanelEvent::PathMoved { from, to } => self.editor_pane.update(cx, |pane, cx| pane.move_path(from, to, cx)),
            ProjectPanelEvent::FastBackup(path) => self.fast_backup(path.clone(), window, cx),
            ProjectPanelEvent::DownloadFromServer(path) => self.download_from_server(path.clone(), window, cx),
            ProjectPanelEvent::UploadToServer(path) => self.confirm_upload_file(path.clone(), window, cx),
            ProjectPanelEvent::DiffWithServer(path) => self.diff_with_server(path.clone(), window, cx),
            ProjectPanelEvent::FileHistory(path) => self.show_file_history(path.clone(), cx),
            ProjectPanelEvent::CompareFiles { left, right } => self.compare_local_files(left.clone(), right.clone(), window, cx),
            ProjectPanelEvent::UploadListRequested(mode) => self.load_upload_list(*mode, window, cx),
            ProjectPanelEvent::UploadFiles(paths) => self.confirm_upload_list(paths.clone(), window, cx),
            ProjectPanelEvent::KeepLocal(path) => self.keep_local(path.clone(), window, cx),
            ProjectPanelEvent::OpenServerBrowser(root) => self.open_server_browser(root.clone(), window, cx),
            ProjectPanelEvent::ResetPanelWidth => self.reset_tree_width(cx),
            ProjectPanelEvent::ForceUpload(path) => self.confirm_force_upload(path.clone(), window, cx),
        }
    }

    /// The tree follows the shown file: open its parents and select it.
    pub(crate) fn reveal_active_file(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.editor_pane.read(cx).active_file_path().map(Path::to_path_buf) else { return };
        self.project_panel.update(cx, |panel, cx| panel.reveal(&path, cx));
    }

    pub(super) fn show_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.show_notice_for(message, None, cx);
    }

    pub(super) fn show_notice_for(&mut self, message: String, file: Option<PathBuf>, cx: &mut Context<Self>) {
        let lowered = message.to_lowercase();
        let topic = if lowered.contains("failed") {
            NoticeTopic::Error
        } else if lowered.contains("upload") {
            NoticeTopic::Upload
        } else if lowered.contains("download") {
            NoticeTopic::Download
        } else {
            NoticeTopic::Info
        };
        self.notice_center.tag_next(topic, file.map(NoticeTarget::File));
        self.hub.read_notice(message);
        cx.notify();
    }

    pub(crate) fn refuse_unsaved(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let unsaved = self.editor_pane.read(cx).is_path_dirty(path);
        if unsaved {
            self.show_notice(format!("Save {} first: it has unsaved changes", file_name(path)), cx);
        }
        unsaved
    }

    pub(super) fn fast_backup(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_unsaved(&path, cx) {
            return;
        }
        
        // If it's a folder, collect all files in it
        if path.is_dir() {
            let folder_path = path.clone();
            let work = cx.background_executor().spawn(async move {
                collect_files_in_folder(&folder_path)
            });
            
            cx.spawn_in(window, async move |this, cx| {
                let files = work.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    if files.is_empty() {
                        this.show_notice(format!("{} is empty", file_name(&path)), cx);
                        return;
                    }
                    
                    let name = file_name(&path);
                    let file_strings: Vec<String> = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                    let Some(connection) = office::connection_for(&file_strings[0]) else {
                        this.show_notice("This folder is not linked to a server".to_string(), cx);
                        return;
                    };
                    
                    this.show_notice(format!("Backing up {} file(s) in {}...", files.len(), name), cx);
                    let work = cx.background_executor().spawn(async move {
                        office::backup::backup_files(&connection, &file_strings)
                    });
                    
                    cx.spawn_in(window, async move |this, cx| {
                        let outcome = work.await;
                        let _ = this.update(cx, |this, cx| match outcome {
                            Ok(result) => {
                                let message = if result.copied.is_empty() {
                                    format!("Nothing backed up: {}", result.skipped.join(", "))
                                } else {
                                    format!("Backed up {} file(s) to {}", result.copied.len(), result.folder.display())
                                };
                                this.show_notice(message, cx);
                            }
                            Err(error) => this.show_notice(format!("Backup failed: {error:#}"), cx),
                        });
                    }).detach();
                });
            }).detach();
            return;
        }
        
        self.run_server_job(
            path,
            "Backing up",
            |connection, file| office::backup::backup_files(connection, &[file.to_string()]),
            |this, result, _, cx| {
                let message = if result.copied.is_empty() {
                    format!("Nothing backed up: {}", result.skipped.join(", "))
                } else {
                    format!("Backed up {} file(s) to {}", result.copied.len(), result.folder.display())
                };
                this.show_notice(message, cx);
            },
            window,
            cx,
        );
    }
}
