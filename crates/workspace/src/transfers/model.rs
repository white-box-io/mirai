use super::*;

pub(super) fn server_label(path: &str) -> String {
    office::connection_for(path).map(|connection| format!("{} · {}@{}", connection.name, connection.user, connection.host)).unwrap_or_default()
}

pub(super) fn relative_label(path: &str) -> String {
    office::connection_for(path).and_then(|connection| connection.relative_path(path).ok()).unwrap_or_else(|| path.to_string())
}

pub(super) fn clean_failure(note: &str) -> String {
    note.trim_start_matches("FAILED").trim_start_matches([':', ' ']).to_string()
}

pub(super) fn looks_blocked(note: &str) -> bool {
    let note = note.to_lowercase();
    note.contains("live copy") || note.contains("changed on the server") || note.contains("live changed")
}

impl Transfer {
    pub(super) fn new(id: u64, kind: TransferKind, title: String) -> Self {
        Self {
            id,
            kind,
            title,
            server: String::new(),
            total: 0,
            downloaded: 0,
            unchanged: 0,
            failed: 0,
            current: String::new(),
            finished: false,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
            items: Vec::new(),
            hidden_lines: 0,
        }
    }

    pub(crate) fn new_upload(id: u64, title: String, paths: &[PathBuf]) -> Self {
        let mut transfer = Self::new(id, TransferKind::Upload, title);
        transfer.total = paths.len();
        transfer.server = paths.first().map(|path| server_label(&path.to_string_lossy())).unwrap_or_default();
        for path in paths.iter().take(MAX_LINES) {
            let relative = relative_label(&path.to_string_lossy());
            transfer.items.push(FileItem::new(path.clone(), relative, ItemState::Queued));
        }
        transfer.hidden_lines = paths.len().saturating_sub(MAX_LINES);
        transfer.activate_next_queued();
        transfer
    }

    fn activate_next_queued(&mut self) {
        if self.items.iter().any(|item| item.state == ItemState::Active) {
            return;
        }
        if let Some(item) = self.items.iter_mut().find(|item| item.state == ItemState::Queued) {
            item.state = ItemState::Active;
        }
    }

    fn push_item(&mut self, item: FileItem) {
        if self.items.len() >= MAX_LINES {
            self.items.remove(0);
            self.hidden_lines += 1;
        }
        self.items.push(item);
    }

    fn settle_item(&mut self, file: &str, state: ItemState) {
        let found = self.items.iter_mut().find(|item| item.path.to_string_lossy() == file);
        match found {
            Some(item) => item.set_state(state),
            None => {
                let mut item = FileItem::new(PathBuf::from(file), relative_label(file), ItemState::Queued);
                item.set_state(state);
                self.push_item(item);
            }
        }
    }

    pub(crate) fn record_upload(&mut self, result: &office::remote::UploadResult) {
        let failed = result.note.starts_with("FAILED") || !result.uploaded;
        if failed {
            self.failed += 1;
        } else {
            self.downloaded += 1;
        }
        self.current = result.file.clone();
        let state = if !failed {
            ItemState::Done
        } else if looks_blocked(&result.note) {
            ItemState::Blocked
        } else {
            ItemState::Failed(clean_failure(&result.note))
        };
        self.settle_item(&result.file, state);
        self.activate_next_queued();
    }

    pub(super) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn handled(&self) -> usize {
        self.downloaded + self.unchanged + self.failed
    }

    pub(super) fn record(&mut self, result: &PullResult) {
        let failed = result.note.starts_with("FAILED");
        if failed {
            self.failed += 1;
        } else if result.downloaded {
            self.downloaded += 1;
        } else {
            self.unchanged += 1;
        }
        self.current = result.file.clone();
        if failed || result.downloaded {
            let state = if failed { ItemState::Failed(clean_failure(&result.note)) } else { ItemState::Done };
            let mut item = FileItem::new(PathBuf::from(&result.file), relative_label(&result.file), ItemState::Queued);
            item.set_state(state);
            self.push_item(item);
        }
    }

    /// "Downloading vendor · 12 / 240" or "vendor · 12 downloaded, 228 up to date".
    pub(super) fn summary(&self) -> String {
        if !self.finished && self.cancelled() {
            return format!("Cancelling {}…", self.title);
        }
        let action = if self.kind == TransferKind::Download { "Downloading" } else { "Uploading" };
        let action_past = if self.kind == TransferKind::Download { "downloaded" } else { "uploaded" };
        if !self.finished {
            return if self.total == 0 { format!("Listing {} on the server…", self.title) } else { format!("{} {} · {} / {}", action, self.title, self.handled(), self.total) };
        }
        if let Some(error) = &self.error {
            return format!("{} · failed: {error}", self.title);
        }
        let failed = if self.failed > 0 { format!(", {} failed", self.failed) } else { String::new() };
        let cancelled = if self.cancelled() { format!(" · cancelled at {} / {}", self.handled(), self.total) } else { String::new() };
        format!("{} · {} {}, {} up to date{failed}{cancelled}", self.title, self.downloaded, action_past, self.unchanged)
    }

    pub(super) fn share(&self) -> f32 {
        if self.finished && self.total > 0 {
            return 1.;
        }
        if self.total == 0 { 0. } else { (self.handled() as f32 / self.total as f32).clamp(0., 1.) }
    }
}

#[derive(Default)]
pub(crate) struct Transfers {
    pub(super) list: Vec<Transfer>,
    pub(super) next_id: u64,
    pub(super) scroll: ScrollHandle,
    /// The row the list last scrolled to; it follows the active file only when that changes, so you can still scroll.
    pub(super) followed: std::cell::Cell<Option<usize>>,
}

impl Transfers {
    pub(crate) fn start_tracking_upload(&mut self, title: String, paths: &[PathBuf]) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.list.push(Transfer::new_upload(id, title, paths));
        if self.list.len() > MAX_TRANSFERS {
            self.list.remove(0);
        }
        id
    }

    pub(crate) fn update_upload(&mut self, id: u64, result: &office::remote::UploadResult) {
        if let Some(transfer) = self.list.iter_mut().find(|t| t.id == id) {
            transfer.record_upload(result);
        }
    }

    pub(crate) fn set_upload_error(&mut self, id: u64, error: String) {
        if let Some(transfer) = self.list.iter_mut().find(|t| t.id == id) {
            transfer.error = Some(error);
        }
    }

    pub(crate) fn finish_upload(&mut self, id: u64) {
        if let Some(transfer) = self.list.iter_mut().find(|t| t.id == id) {
            transfer.finished = true;
            for item in transfer.items.iter_mut().filter(|item| item.is_active()) {
                item.set_state(ItemState::Failed(transfer.error.clone().unwrap_or_else(|| "no result".to_string())));
            }
        }
    }

    pub(super) fn set_item_state(&mut self, id: u64, path: &Path, state: ItemState) {
        let Some(transfer) = self.list.iter_mut().find(|t| t.id == id) else { return };
        if let Some(item) = transfer.items.iter_mut().find(|item| item.path == path) {
            item.set_state(state);
        }
    }

    pub(super) fn clear_done(&mut self) {
        for transfer in &mut self.list {
            transfer.items.retain(|item| item.state != ItemState::Done);
        }
        self.list.retain(|transfer| !transfer.finished || transfer.failed > 0 || transfer.error.is_some() || !transfer.items.is_empty());
    }

    pub(super) fn has_failed_uploads(&self) -> bool {
        self.list.iter().any(|transfer| transfer.kind == TransferKind::Upload && transfer.items.iter().any(|item| matches!(item.state, ItemState::Failed(_))))
    }

    /// Removes and returns every failed upload path, one list per transfer, so each can be retried on its own connection.
    pub(super) fn take_failed_uploads(&mut self) -> Vec<Vec<PathBuf>> {
        let mut batches = Vec::new();
        for transfer in self.list.iter_mut().filter(|transfer| transfer.kind == TransferKind::Upload) {
            let failed: Vec<PathBuf> = transfer.items.iter().filter(|item| matches!(item.state, ItemState::Failed(_))).map(|item| item.path.clone()).collect();
            if failed.is_empty() {
                continue;
            }
            transfer.items.retain(|item| !matches!(item.state, ItemState::Failed(_)));
            batches.push(failed);
        }
        batches
    }

    pub(super) fn summary_line(&self) -> String {
        let (mut uploading, mut downloading, mut done, mut failed, mut blocked) = (0, 0, 0, 0, 0);
        for transfer in &self.list {
            if transfer.kind == TransferKind::Download && !transfer.finished {
                downloading += 1;
            }
            for item in &transfer.items {
                match &item.state {
                    ItemState::Queued | ItemState::Active => uploading += 1,
                    ItemState::Done => done += 1,
                    ItemState::Failed(_) => failed += 1,
                    ItemState::Blocked => blocked += 1,
                    ItemState::Skipped => {}
                }
            }
        }
        let parts = [(uploading, "uploading"), (downloading, "downloading"), (done, "done"), (failed, "failed"), (blocked, "blocked")];
        let shown: Vec<String> = parts.iter().filter(|(count, _)| *count > 0).map(|(count, label)| format!("{count} {label}")).collect();
        if shown.is_empty() { "Nothing running".to_string() } else { shown.join(" · ") }
    }
}
