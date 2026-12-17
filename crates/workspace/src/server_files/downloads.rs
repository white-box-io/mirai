use super::*;

impl MiraiWindow {
    /// From the server drawer: bring the file down (local copy backed up first), then open it.
    pub(crate) fn download_and_open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_unsaved(&path, cx) {
            return;
        }
        let opened = path.clone();
        self.start_download(
            path,
            move |this, _, window, cx| {
                crate::editor_header::invalidate_server_state();
                crate::live_server::forget_live_note(&opened);
                this.editor_pane.update(cx, |pane, cx| pane.reload_path(&opened, window, cx));
                this.open_file(opened.clone(), window, cx);
                this.project_panel.update(cx, |panel, cx| panel.refresh(cx));
            },
            window,
            cx,
        );
    }

    pub(crate) fn download_from_server(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if path.is_dir() {
            self.download_folder(path, window, cx);
            return;
        }
        if self.refuse_unsaved(&path, cx) {
            return;
        }
        self.download_folder(path, window, cx);
    }

    /// One file, or every server file under a folder, comes down (local copies backed up first); open tabs
    /// reload. Progress shows in the status bar and the Transfers sheet.
    pub(crate) fn download_folder(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let target = path.to_string_lossy().into_owned();
        self.start_download(
            path,
            move |this, results, window, cx| {
                crate::editor_header::invalidate_server_state();
                let Some(connection) = office::connection_for(&target) else { return };
                for result in results.iter().filter(|result| result.downloaded) {
                    let full = connection.local_path(&result.file);
                    crate::live_server::forget_live_note(&full);
                    this.editor_pane.update(cx, |pane, cx| pane.reload_path(&full, window, cx));
                }
                this.project_panel.update(cx, |panel, cx| panel.refresh(cx));
            },
            window,
            cx,
        );
    }

    pub(crate) fn diff_with_server(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_unsaved(&path, cx) {
            return;
        }
        let file = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&file) else {
            self.show_notice("This folder is not linked to a server".to_string(), cx);
            return;
        };
        let shown_path = connection.relative_path(&file).unwrap_or_else(|_| file_name(&path));
        let title = format!("{shown_path}  server \u{2194} local");
        let mirai = cx.entity().downgrade();
        let diff = cx.new(|cx| DiffView::new(path.clone(), shown_path, mirai, cx));
        diff_view::open_diff_dialog(diff.clone(), title, window, cx);

        let work = cx.background_executor().spawn(async move { compare_with_server(&connection, &file) });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            let _ = this.update_in(cx, |_, _, cx| match outcome {
                Ok(rows) => {
                    let (added, removed) = office::side_by_side::count_changes(&rows);
                    diff.update(cx, |view, cx| view.set_state(DiffState::Ready { rows, added, removed }, cx));
                }
                Err(error) => diff.update(cx, |view, cx| view.set_state(DiffState::Failed(format!("{error:#}")), cx)),
            });
        })
        .detach();
    }

    pub(super) fn compare_local_files(&mut self, left: PathBuf, right: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_unsaved(&left, cx) || self.refuse_unsaved(&right, cx) {
            return;
        }
        let title = format!("{} \u{2194} {}", file_name(&left), file_name(&right));
        self.show_notice(format!("Comparing {}...", title), cx);
        let work = cx.background_executor().spawn(async move {
            let left_text = read_capped(&left)?;
            let right_text = read_capped(&right)?;
            Ok::<_, String>(office::side_by_side::align_lines(&left_text, &right_text))
        });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            let _ = this.update_in(cx, |this, window, cx| match outcome {
                Ok(rows) => this.show_git_diff(title, rows, window, cx),
                Err(message) => this.show_notice(format!("Could not compare: {message}"), cx),
            });
        })
        .detach();
    }
}
