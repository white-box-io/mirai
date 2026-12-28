use super::*;

impl MiraiWindow {
    pub(crate) fn confirm_upload_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_unsaved(&path, cx) {
            return;
        }
        
        // If it's a folder, collect all files in it
        if path.is_dir() {
            self.confirm_upload_folder(path, window, cx);
            return;
        }
        
        let file = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&file) else {
            self.show_notice("This folder is not linked to a server".to_string(), cx);
            return;
        };
        if connection.remote_path(&file).is_err() {
            self.show_notice(format!("{} is outside the linked project", file_name(&path)), cx);
            return;
        }
        self.upload_after_check(vec![path], crate::upload_check::PreflightMode::Confirm, window, cx);
    }

    pub(super) fn confirm_upload_folder(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let folder = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&folder) else {
            self.show_notice("This folder is not linked to a server".to_string(), cx);
            return;
        };
        let Ok(remote_path) = connection.remote_path(&folder) else {
            self.show_notice(format!("{} is outside the linked project", file_name(&path)), cx);
            return;
        };
        
        // Collect all files in the folder
        let folder_path = path.clone();
        let view = cx.entity();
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
                
                let destination = format!("{}@{}:{}", connection.user, connection.host, remote_path);
                let count = files.len();
                window.open_dialog(cx, move |dialog, _, cx| {
                    let view = view.clone();
                    let files = files.clone();
                    dialog
                        .title(format!("Upload folder with {} file(s)?", count))
                        .child(
                            v_flex()
                                .gap_2()
                                .child(div().text_size(ui::kit::tokens::text_ui(cx)).child(format!("This uploads all {} file(s) in the folder. Each server copy is backed up first.", count)))
                                .child(div().p_2().rounded(cx.theme().radius).bg(cx.theme().background).font_family(cx.theme().mono_font_family.clone()).text_size(ui::kit::tokens::text_ui_sm(cx)).child(destination.clone())),
                        )
                        .footer(
                            DialogFooter::new()
                                .child(DialogClose::new().child(Button::new("upload-folder-cancel").label("Cancel").outline()))
                                .child({
                                    let view = view.clone();
                                    let files = files.clone();
                                    Button::new("upload-folder-force").label("Force upload").outline().tooltip("Skip the server-change checks").on_click(move |_, window, cx| {
                                        window.close_dialog(cx);
                                        view.update(cx, |this, cx| this.upload_list(files.clone(), true, window, cx));
                                    })
                                })
                                .child(DialogAction::new().child(Button::new("upload-folder-ok").label("Upload").danger())),
                        )
                        .on_ok(move |_, window, cx| {
                            view.update(cx, |this, cx| this.upload_list(files.clone(), false, window, cx));
                            true
                        })
                });
            });
        }).detach();
    }

    pub(super) fn load_upload_list(&mut self, mode: UploadMode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.project_panel.read(cx).root().map(Path::to_path_buf) else { return };
        let Some(connection) = office::connection_for(&root.to_string_lossy()) else {
            self.show_notice("This folder is not linked to a server".to_string(), cx);
            self.project_panel.update(cx, |panel, cx| panel.close_upload_list(cx));
            return;
        };
        let work = cx.background_executor().spawn(async move { upload_groups(mode, &connection) });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            let _ = this.update_in(cx, |this, _, cx| match outcome {
                Ok(groups) => this.project_panel.update(cx, |panel, cx| panel.show_upload_list(mode, groups, cx)),
                Err(error) => {
                    this.show_notice(format!("Server check failed: {error:#}"), cx);
                    this.project_panel.update(cx, |panel, cx| panel.close_upload_list(cx));
                }
            });
        })
        .detach();
    }

    pub(crate) fn confirm_force_upload(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_unsaved(&path, cx) {
            return;
        }
        
        // If it's a folder, collect all files and force upload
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
                    this.upload_list(files, true, window, cx);
                });
            }).detach();
            return;
        }
        
        let file = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&file) else {
            self.show_notice("This folder is not linked to a server".to_string(), cx);
            return;
        };
        let Ok(remote_path) = connection.remote_path(&file) else { return };
        let destination = format!("{}@{}:{}", connection.user, connection.host, remote_path);
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let view = view.clone();
            let path = path.clone();
            dialog
                .title("Force upload?")
                .child(
                    v_flex()
                        .gap_2()
                        .child(div().text_size(ui::kit::tokens::text_ui(cx)).child("Replaces the server copy even if it changed on the server. The server copy is backed up first."))
                        .child(div().p_2().rounded(cx.theme().radius).bg(cx.theme().background).font_family(cx.theme().mono_font_family.clone()).text_size(ui::kit::tokens::text_ui_sm(cx)).child(destination.clone())),
                )
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("force-upload-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("force-upload-ok").label("Force upload").danger())),
                )
                .on_ok(move |_, window, cx| {
                    view.update(cx, |this, cx| this.upload_list(vec![path.clone()], true, window, cx));
                    true
                })
        });
    }

    pub(crate) fn keep_local(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.thread_uploads.mark_stale();
        let file = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&file) else { return };
        match office::upload_list::keep_local(&connection, &file) {
            Ok(()) => self.show_notice(format!("{} stays local: never listed for upload", connection.relative_path(&file).unwrap_or(file)), cx),
            Err(error) => self.show_notice(format!("Keep local failed: {error:#}"), cx),
        }
        if let Some(mode) = self.project_panel.read(cx).upload_mode() {
            self.project_panel.update(cx, |panel, cx| panel.request_upload_list(mode, cx));
        }
        let _ = window;
    }

    pub(crate) fn confirm_upload_list(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if paths.iter().any(|path| self.refuse_unsaved(path, cx)) {
            return;
        }
        self.upload_after_check(paths, crate::upload_check::PreflightMode::Confirm, window, cx);
    }

    /// Uploads one by one on a background thread; each row shows its result as soon as that file is done.
    pub(crate) fn upload_list(&mut self, paths: Vec<PathBuf>, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.upload_list_observed(paths, force, None, window, cx);
    }
}
