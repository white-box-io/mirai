use super::*;

type ModifiedTime = Option<std::time::SystemTime>;

/// The files whose modified time on disk is no longer the one seen at the last read, with that seen time.
pub(super) fn files_changed_since_read(watched: Vec<(PathBuf, ModifiedTime)>, disk_time: impl Fn(&Path) -> ModifiedTime) -> Vec<(PathBuf, ModifiedTime)> {
    watched.into_iter().filter(|(path, seen)| disk_time(path) != *seen).collect()
}

/// A save is an outside overwrite when the file on disk changed since this tab last read or wrote it.
/// A file that is gone is not a conflict: saving just writes it again.
pub(super) fn is_outside_change(seen: ModifiedTime, on_disk: ModifiedTime) -> bool {
    on_disk.is_some() && on_disk != seen
}

impl EditorPane {
    /// Servers publish diagnostics on their own time; look for new ones a few times a second.
    pub(super) fn start_diagnostics_poll(&mut self, cx: &mut Context<Self>) {
        if self.diagnostics_task.is_some() {
            return;
        }
        self.diagnostics_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DIAGNOSTICS_POLL).await;
                if this.update(cx, |pane, cx| pane.show_new_diagnostics(cx)).is_err() {
                    break;
                }
            }
        }));
    }

    /// A rendered markdown tab follows its file on disk (an agent rewriting a plan): look every couple of seconds.
    pub(super) fn start_markdown_watch(&mut self, cx: &mut Context<Self>) {
        if self.markdown_watch.is_some() {
            return;
        }
        self.markdown_watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(MARKDOWN_WATCH).await;
                let still_open = this.update(cx, |pane, cx| {
                    let Some(file) = pane.files.get(pane.active) else { return };
                    if file.markdown_view && !file.dirty && modified_time(&file.path) != file.seen_modified {
                        pane.markdown_changed_on_disk = true;
                        cx.notify();
                    }
                });
                if still_open.is_err() {
                    break;
                }
            }
        }));
    }

    /// Checks every open non-readonly file for changes on disk (an agent rewriting a file
    /// while it's open). Reloads any that changed and are not dirty. Runs every 5 seconds;
    /// the disk lookups run on a background thread.
    pub(super) fn start_file_watch(&mut self, cx: &mut Context<Self>) {
        if self.file_watch.is_some() {
            return;
        }
        self.file_watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FILE_WATCH).await;
                let Ok(watched) = this.update(cx, |pane, _| pane.watched_files()) else { break };
                let changed = cx.background_executor().spawn(async move { files_changed_since_read(watched, modified_time) }).await;
                if this.update(cx, |pane, cx| pane.queue_changed_files(changed, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    /// Path and last seen modified time of each open file the watch looks at.
    fn watched_files(&self) -> Vec<(PathBuf, Option<std::time::SystemTime>)> {
        self.files.iter().filter(|file| !file.read_only || file.is_media()).map(|file| (file.path.clone(), file.seen_modified)).collect()
    }

    /// Clean files that changed on disk are reloaded; files with unsaved edits get the conflict bar.
    /// Files read or saved again while the lookup ran are skipped.
    fn queue_changed_files(&mut self, changed: Vec<(PathBuf, Option<std::time::SystemTime>)>, cx: &mut Context<Self>) {
        let mut still_changed: Vec<PathBuf> = Vec::new();
        let mut conflicts: Vec<PathBuf> = Vec::new();
        for (path, seen) in changed {
            let Some(file) = self.files.iter().find(|file| file.path == path && (!file.read_only || file.is_media()) && file.seen_modified == seen) else { continue };
            if file.dirty {
                conflicts.push(path);
            } else {
                still_changed.push(path);
            }
        }
        self.flag_disk_conflicts(conflicts, cx);
        if !still_changed.is_empty() {
            self.files_changed_on_disk.extend(still_changed);
            cx.notify();
        }
    }

    /// Reloads every open file that changed on disk since it was last read. Called from render.
    pub(super) fn reload_changed_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for path in std::mem::take(&mut self.files_changed_on_disk) {
            self.reload_path(&path, window, cx);
        }
    }

    /// Once a minute, shut down servers that have had no open file for ten minutes.
    pub(super) fn start_idle_check(&mut self, cx: &mut Context<Self>) {
        if self.idle_task.is_some() {
            return;
        }
        self.idle_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(IDLE_CHECK).await;
                if this.update(cx, |pane, _| pane.servers.stop_idle()).is_err() {
                    break;
                }
            }
        }));
    }

    /// Turns the error lens on or off and redraws every open file's problems.
    pub fn set_error_lens(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.error_lens == on {
            return;
        }
        self.error_lens = on;
        for file in &mut self.files {
            file.shown_diagnostics = u64::MAX;
        }
        self.show_new_diagnostics(cx);
    }

    pub(super) fn show_new_diagnostics(&mut self, cx: &mut Context<Self>) {
        // Extensions report problems and register providers on their own time too.
        self.sync_host_documents(cx);
        self.install_host_language_providers(cx);
        self.refresh_host_hints(cx);
        let any_host_problems = vscode_exthost::features::diagnostics::revision() != 0;
        let mut changed = false;
        for file in &mut self.files {
            if file.server.is_none() && !any_host_problems {
                continue;
            }
            // Only files whose own problems changed are redrawn.
            let host_revision = if any_host_problems { vscode_exthost::features::diagnostics::revision_for(&file.path.to_string_lossy()) } else { 0 };
            let server_revision = file.server.as_ref().map(|server| server.client.diagnostics_revision(&file.path)).unwrap_or(0);
            let revision = server_revision ^ host_revision.rotate_left(40);
            if revision == file.shown_diagnostics {
                continue;
            }
            file.shown_diagnostics = revision;
            changed = true;
            let mut items = file.server.as_ref().map(|server| server.client.diagnostics(&file.path)).unwrap_or_default();
            items.extend(vscode_exthost::features::diagnostics::for_path(&file.path.to_string_lossy()).iter().map(crate::host_language_convert::diagnostic));
            // Off (the default): problem text shows only in the hover popup, never after the line.
            let lens = if self.error_lens { crate::diagnostic_lens::lens_hints(&items, &file.editor.read(cx).text().to_string(), cx) } else { Vec::new() };
            file.editor.update(cx, |editor, cx| {
                editor.set_diagnostic_lens(lens, cx);
                if let Some(set) = editor.diagnostics_mut() {
                    set.clear();
                    set.extend(items);
                }
                cx.notify();
            });
        }
        if changed {
            self.refresh_problem_counts(cx);
        }
    }

    pub(super) fn refresh_dirty(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        self.markdown_text.take();
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        file.edited_at = Some(Instant::now());
        file.revision += 1;
        let text = file.editor.read(cx).text();
        let dirty = !file.read_only && !file.very_large && (text.len() != file.saved_text.len() || *text != file.saved_text.as_str());
        if dirty != file.dirty {
            file.dirty = dirty;
            if dirty {
                file.preview = false;
            }
            cx.notify();
        }
        // A search results tab is no file, so it has no recovery copy.
        if file.dirty && !crate::search_editor::is_search_tab(&file.path) {
            let path = file.path.clone();
            let now = Instant::now();
            let should_save = self.last_recovery_save.get(&path).map_or(true, |&last| now.duration_since(last) >= Duration::from_secs(2));
            if should_save {
                self.last_recovery_save.insert(path.clone(), now);
                let text = file.editor.read(cx).text().clone();
                cx.background_spawn(async move { recovery::save(&path, &text.to_string()) }).detach();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn at(seconds: u64) -> ModifiedTime {
        Some(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    #[::core::prelude::v1::test]
    fn watch_reports_only_files_that_changed() {
        let watched = vec![(PathBuf::from("same.rs"), at(5)), (PathBuf::from("newer.rs"), at(5)), (PathBuf::from("gone.rs"), at(5))];
        let disk = |path: &Path| match path.to_str() {
            Some("same.rs") => at(5),
            Some("newer.rs") => at(9),
            _ => None,
        };
        let changed = files_changed_since_read(watched, disk);
        assert_eq!(changed, vec![(PathBuf::from("newer.rs"), at(5)), (PathBuf::from("gone.rs"), at(5))]);
    }

    #[::core::prelude::v1::test]
    fn own_save_is_not_an_outside_change() {
        assert!(!is_outside_change(at(5), at(5)));
        assert!(is_outside_change(at(5), at(6)));
        assert!(!is_outside_change(at(5), None));
        assert!(is_outside_change(None, at(6)));
    }
}
