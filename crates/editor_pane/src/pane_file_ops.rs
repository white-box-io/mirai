use super::*;

impl EditorPane {
    /// Re-reads an open file from disk (after a download), dropping unsaved edits.
    pub fn reload_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(file) = self.files.iter_mut().find(|file| file.is_media() && file.path == path) {
            file.seen_modified = modified_time(path);
            if let Some(media) = file.media.clone() {
                media.update(cx, |media, cx| media.reload(window, cx));
            }
            cx.notify();
            return;
        }
        let Some(file) = self.files.iter_mut().find(|file| !file.read_only && file.path == path) else { return };
        let loaded = match load_text_file(path) {
            Ok(loaded) => loaded,
            Err(_) => {
                file.seen_modified = modified_time(path);
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                self.notice = Some(format!("{name} was deleted or cannot be read"));
                cx.notify();
                return;
            }
        };
        let text = loaded.text;
        self.markdown_text.take();
        let (editor_text, saved_text) = if file.very_large { (text, String::new()) } else { (text.clone(), text) };
        file.saved_text = saved_text;
        file.dirty = false;
        file.encoding = loaded.encoding;
        file.revision += 1;
        file.seen_modified = loaded.modified;
        let old = file.editor.read(cx).value().to_string();
        file.editor.update(cx, |editor, cx| editor.set_value(editor_text, window, cx));
        let new = file.editor.read(cx).value().to_string();
        if old != new {
            let ranges = agent_flash::changed_line_ranges(&old, &new);
            let agent = live_edits::editor_within(&file.path, agent_flash::LIVE_EDIT_WINDOW).unwrap_or_else(|| "Agent".to_string());
            file.agent_flash.show(&file.editor, ranges, agent, cx);
        }
        if let Some(server) = &file.server {
            server.client.sync_document(&file.path, &file.saved_text);
        }
        let editor_id = file.editor.entity_id();
        self.color_brackets(editor_id, cx);
        cx.notify();
    }

    /// Closes every tab at `path` or inside it (after a delete).
    pub fn close_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let active_path = self.files.get(self.active).map(|file| file.path.clone());
        self.files.retain(|file| file.read_only || !file.path.starts_with(path));
        self.active = active_path.and_then(|active| self.files.iter().position(|file| file.path == active)).unwrap_or(0).min(self.files.len().saturating_sub(1));
        self.overlay = None;
        self.refresh_problem_counts(cx);
        self.report_host_editors(cx);
        cx.notify();
    }

    /// Points tabs at the new location after a rename or move.
    pub fn move_path(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        for file in self.files.iter_mut().filter(|file| !file.read_only) {
            if let Ok(rest) = file.path.strip_prefix(from) {
                let new_path = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
                move_server_document(file, new_path, cx);
            }
        }
        self.refresh_problem_counts(cx);
        cx.notify();
    }

    /// Reloads the rendered markdown tab the watch found changed (the reload needs the window, which only render has).
    pub(super) fn reload_changed_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.markdown_changed_on_disk) {
            return;
        }
        let Some(path) = self.files.get(self.active).map(|file| file.path.clone()) else { return };
        self.reload_path(&path, window, cx);
    }

    /// Whether the shown markdown file is rendered; None when it is not markdown.
    pub fn markdown_rendered(&self) -> Option<bool> {
        self.files.get(self.active).filter(|file| markdown_view::is_markdown(&file.path)).map(|file| file.markdown_view)
    }

    pub fn toggle_markdown_view(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.files.get_mut(self.active) {
            file.markdown_view = !file.markdown_view;
        }
        cx.notify();
    }

    pub fn close(&mut self, index: usize, cx: &mut Context<Self>) {
        self.close_inner(index, true, cx);
    }

    pub(super) fn close_inner(&mut self, index: usize, remember: bool, cx: &mut Context<Self>) {
        if index >= self.files.len() {
            return;
        }
        let closed = self.files.remove(index);
        if let Some(media) = closed.media.clone() {
            media.update(cx, |media, cx| media.close(cx));
        }
        if remember && !closed.read_only {
            self.remember_closed(closed.path.clone());
        }
        recovery::clear(&closed.path);
        self.last_recovery_save.remove(&closed.path);
        self.overlay = None;
        self.refresh_problem_counts(cx);
        if self.active > index || self.active >= self.files.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.report_host_editors(cx);
        cx.notify();
    }
}
