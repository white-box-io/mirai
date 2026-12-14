use super::*;

impl MiraiWindow {
    /// Downloads one file or a whole folder (`path.is_dir()`), then calls `done` with every result.
    pub(crate) fn start_download(&mut self, path: PathBuf, done: impl FnOnce(&mut Self, Vec<PullResult>, &mut Window, &mut Context<Self>) + 'static, window: &mut Window, cx: &mut Context<Self>) {
        let target = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&target) else {
            self.hub.read_notice("This folder is not linked to a server".to_string());
            cx.notify();
            return;
        };
        let is_folder = path.is_dir();
        self.transfers.next_id += 1;
        let id = self.transfers.next_id;
        let mut transfer = Transfer::new(id, TransferKind::Download, file_name(&path));
        transfer.server = server_label(&target);
        let cancel = transfer.cancel.clone();
        self.transfers.list.push(transfer);
        if self.transfers.list.len() > MAX_TRANSFERS {
            self.transfers.list.remove(0);
        }
        cx.notify();
        let (sender, receiver) = std::sync::mpsc::channel::<TransferEvent>();
        std::thread::spawn(move || {
            let files = if is_folder {
                match office::remote::server_files_under(&connection, &target) {
                    Ok(files) => files,
                    Err(error) => {
                        // Better error message for non-existent folders
                        let error_msg = format!("{error:#}");
                        let message = if error_msg.contains("not found") || error_msg.contains("404") {
                            format!("Folder does not exist on server. Create it locally first, then upload it.")
                        } else {
                            error_msg
                        };
                        let _ = sender.send(TransferEvent::Failed(message));
                        return;
                    }
                }
            } else {
                vec![target]
            };
            let _ = sender.send(TransferEvent::Total(files.len()));
            if files.is_empty() || cancel.load(Ordering::Relaxed) {
                return;
            }
            if let Err(error) = office::remote::pull_files_each(&connection, &files, |result| {
                let _ = sender.send(TransferEvent::File(result));
                !cancel.load(Ordering::Relaxed)
            }) {
                let _ = sender.send(TransferEvent::Failed(format!("{error:#}")));
            }
        });
        let receiver = std::sync::Arc::new(std::sync::Mutex::new(receiver));
        cx.spawn_in(window, async move |this, cx| {
            let mut results = Vec::new();
            loop {
                let receiver = receiver.clone();
                let next = cx.background_executor().spawn(async move { receiver.lock().ok().and_then(|receiver| receiver.recv().ok()) }).await;
                let Some(event) = next else { break };
                let _ = this.update(cx, |this, cx| {
                    let Some(transfer) = this.transfers.list.iter_mut().find(|transfer| transfer.id == id) else { return };
                    match event {
                        TransferEvent::Total(total) => transfer.total = total,
                        TransferEvent::File(result) => {
                            transfer.record(&result);
                            results.push(result);
                        }
                        TransferEvent::Failed(message) => transfer.error = Some(message),
                    }
                    cx.notify();
                });
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(transfer) = this.transfers.list.iter_mut().find(|transfer| transfer.id == id) {
                    transfer.finished = true;
                    let summary = transfer.summary();
                    this.hub.read_notice(summary);
                }
                done(this, results, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Status bar item: the running transfer, or the last one. None when nothing was transferred yet.
    pub(crate) fn render_transfer_status(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let theme = cx.theme().clone();
        let transfer = self.transfers.list.iter().rev().find(|transfer| !transfer.finished).or(self.transfers.list.last())?;
        let icon = if !transfer.finished {
            ui::spinner(theme.primary).into_any_element()
        } else if transfer.error.is_some() || transfer.failed > 0 {
            div().text_color(theme.danger).child("✕").into_any_element()
        } else {
            div().text_color(theme.success).child("✓").into_any_element()
        };
        Some(
            h_flex()
                .id("transfer-status")
                .gap_1()
                .items_center()
                .max_w(px(360.))
                .cursor_pointer()
                .hover(|style| style.text_color(theme.foreground))
                .child(icon)
                .child(div().truncate().child(transfer.summary()))
                .on_click(cx.listener(|this, _, window, cx| this.open_transfers_sheet(window, cx))),
        )
    }

    pub(crate) fn open_transfers_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.open_sheet(cx, move |sheet, _, cx| fill_sheet(sheet, &view, cx));
    }

    pub(super) fn retry_failed_uploads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for paths in self.transfers.take_failed_uploads() {
            self.upload_list(paths, false, window, cx);
        }
        cx.notify();
    }
}
