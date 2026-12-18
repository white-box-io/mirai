use super::*;
use crate::watcher::{MIN_RELOAD_GAP, reload_due};

impl ProjectPanel {
    pub(super) fn row_count(&self) -> usize {
        match self.upload_view {
            UploadView::Off => self.entries.len(),
            _ => self.upload_view.rows().len(),
        }
    }

    /// Reads the expanded tree on a background thread; the current rows stay until the result is applied.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.reload_generation = self.reload_generation.wrapping_add(1);
        let generation = self.reload_generation;
        self.reload_task = None;
        let Some(root) = self.root.clone() else {
            self.entries.clear();
            return;
        };
        self.sync_watcher(&root);
        let expanded = self.expanded.clone();
        let task = cx.spawn(async move |this, cx| {
            let (read_root, read_expanded) = (root.clone(), expanded.clone());
            let entries = cx.background_executor().spawn(async move { visible_entries(&read_root, &read_expanded) }).await;
            let _ = this.update(cx, |panel, cx| {
                if !reload_is_current(generation, panel.reload_generation) {
                    return;
                }
                panel.reload_task = None;
                if panel.root.as_ref() != Some(&root) || panel.expanded != expanded {
                    return;
                }
                panel.entries = entries;
                if let Some(pending) = &panel.pending {
                    insert_new_row(&mut panel.entries, &root, pending);
                }
                if let Some(path) = panel.scroll_after_reload.take() {
                    panel.scroll_to_path_now(&path);
                }
                cx.notify();
            });
        });
        self.reload_task = Some(task);
    }

    /// Reads the tree again (the file exclude list changed).
    pub fn reload_tree(&mut self, cx: &mut Context<Self>) {
        self.reload(cx);
        cx.notify();
    }

    pub(super) fn sync_watcher(&mut self, root: &Path) {
        self.watcher.set_root(root);
    }

    /// A folder changed on disk: the folders are read on a background thread and the rows swapped in when ready.
    pub(super) fn refresh_if_changed(&mut self, cx: &mut Context<Self>) {
        if self.watcher.take_polling_notice() {
            cx.emit(ProjectPanelEvent::Notice(crate::watcher::POLLING_NOTICE.to_string()));
        }
        let due = reload_due(self.last_reload, std::time::Instant::now(), MIN_RELOAD_GAP);
        if self.reload_task.is_some() || !due || !self.watcher.take_changed() {
            return;
        }
        self.last_reload = Some(std::time::Instant::now());
        self.reload(cx);
        self.refresh_git_status(cx);
    }

    pub(crate) fn refresh_git_status(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            self.git.clear();
            self.git_task = None;
            return;
        };
        self.git_task = Some(cx.spawn(async move |this, cx| {
            let looked_at = root.clone();
            let status = cx.background_executor().spawn(async move { git_status::read(&root) }).await;
            let _ = this.update(cx, |panel, cx| {
                if panel.root.as_ref() == Some(&looked_at) && panel.git != status {
                    panel.git = status;
                    cx.notify();
                }
            });
        }));
    }

    pub(crate) fn scroll_to_path(&mut self, path: &Path) {
        if self.entries.iter().any(|entry| entry.path == path) {
            self.scroll_to_path_now(path);
        } else {
            self.scroll_after_reload = Some(path.to_path_buf());
        }
    }

    fn scroll_to_path_now(&self, path: &Path) {
        if let Some(index) = self.entries.iter().position(|entry| entry.path == path) {
            self.scroll.scroll_to_item(index, ScrollStrategy::Center);
        }
    }

    pub(super) fn click_entry(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        let is_edit_row = self.pending.as_ref().is_some_and(|pending| pending.row_path() == entry.path);
        if is_edit_row {
            return;
        }
        self.cancel_edit(window, cx);
        self.focus_handle.focus(window, cx);
        self.selected = Some(entry.path.clone());
        self.activate(entry, cx);
        cx.notify();
    }
}

fn reload_is_current(generation: u64, current_generation: u64) -> bool {
    generation == current_generation
}

#[cfg(test)]
mod tests {
    use super::reload_is_current;

    #[test]
    fn an_older_reload_result_is_dropped() {
        assert!(!reload_is_current(3, 4));
        assert!(reload_is_current(4, 4));
    }
}
