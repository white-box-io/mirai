use super::*;

impl EditorPane {
    /// Path of the shown tab when it is a real file.
    pub fn active_file_path(&self) -> Option<&Path> {
        self.files.get(self.active).filter(|file| !file.read_only).map(|file| file.path.as_path())
    }

    pub fn is_path_dirty(&self, path: &Path) -> bool {
        self.files.iter().any(|file| file.dirty && file.path == path)
    }

    /// Writes the active file to disk. Ok(None) = nothing open.
    /// A file changed on disk since it was read is not overwritten at once: saving it again within 10 s does.
    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<Option<PathBuf>, String> {
        self.save_file(self.active, true, window, cx)
    }

    /// Like `save_active` for any tab, but never overwrites a file changed on disk (auto-save uses this).
    pub fn save_index(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Result<Option<PathBuf>, String> {
        self.save_file(index, false, window, cx)
    }

    /// Ok when saving may go ahead; Err(message) when an outside change on disk is in the way.
    fn check_disk_unchanged(&mut self, index: usize, may_confirm: bool) -> Result<(), String> {
        let Some(file) = self.files.get(index) else { return Ok(()) };
        if !is_outside_change(file.seen_modified, modified_time(&file.path)) {
            return Ok(());
        }
        let armed = self.overwrite_armed.as_ref().is_some_and(|(path, armed_at)| *path == file.path && armed_at.elapsed() < OVERWRITE_CONFIRM_WINDOW);
        if may_confirm && armed {
            self.overwrite_armed = None;
            return Ok(());
        }
        let name = file.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if !may_confirm {
            return Err(format!("{name} changed on disk, so it was not auto-saved. Save it by hand to overwrite, or reload it."));
        }
        self.overwrite_armed = Some((file.path.clone(), Instant::now()));
        Err(format!("{name} changed on disk. Save again within 10 s to overwrite, or reload it."))
    }

    fn save_file(&mut self, index: usize, may_confirm: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<Option<PathBuf>, String> {
        if let Some(result) = self.save_search_tab(index, may_confirm, window, cx) {
            return result;
        }
        let Some(file) = self.files.get(index) else { return Ok(None) };
        if file.read_only || file.large_readonly {
            return Err("this tab is read-only".to_string());
        }
        self.check_disk_unchanged(index, may_confirm)?;
        let (trim, final_newline) = (self.options.trim_trailing_whitespace, self.options.insert_final_newline);
        let Some(file) = self.files.get_mut(index) else { return Ok(None) };
        let current = file.editor.read(cx).value().to_string();
        let text = match crate::save_cleanup::cleaned_for_save(&current, trim, final_newline) {
            Some(cleaned) => {
                file.editor.update(cx, |editor, cx| {
                    let cursor = editor.cursor_position();
                    editor.set_value(cleaned.clone(), window, cx);
                    editor.set_cursor_position(cursor, window, cx);
                });
                cleaned
            }
            None => current,
        };
        crate::atomic_write::write_atomic(&file.path, &text_encoding::encode(&text, file.encoding)).map_err(|error| format!("could not save {}: {error}", file.path.display()))?;
        file.seen_modified = modified_time(&file.path);
        file.saved_text = text.to_string();
        file.dirty = false;
        recovery::clear(&file.path);
        self.last_recovery_save.remove(&file.path);
        if let Some(server) = &file.server {
            server.client.save_document(&file.path, &file.saved_text);
        }
        let saved = file.path.clone();
        let editor_id = file.editor.entity_id();
        let saved_text = file.saved_text.clone();
        if self.should_format_on_save(&saved) {
            self.format_after_save(editor_id, saved.clone(), saved_text, window, cx);
        }
        self.refresh_git_marks(editor_id, std::time::Duration::from_millis(50), cx);
        self.report_host_saved(editor_id, cx);
        cx.notify();
        Ok(Some(saved))
    }

    /// Shift+Alt+F: Prettier when the project has it, else the language server's formatting. The tab stays unsaved.
    pub fn format_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        if file.read_only {
            return;
        }
        let editor_id = file.editor.entity_id();
        if self.format_via_host(editor_id, FormatPurpose::Command, window, cx) {
            return;
        }
        self.format_document_without_host(window, cx);
    }

    /// Prettier (or the language server) on the shown tab, the way Format Document worked before the host.
    pub(super) fn format_document_without_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        if file.read_only {
            return;
        }
        let (editor, path, text) = (file.editor.clone(), file.path.clone(), file.editor.read(cx).value().to_string());
        let tab_size = self.tab_size as u32;
        let client = file.server.as_ref().map(|server| server.client.clone());
        cx.spawn_in(window, async move |this, cx| {
            let (format_path, format_text) = (path.clone(), text.clone());
            let formatted: Result<Option<String>, String> = cx
                .background_executor()
                .spawn(async move {
                    if let Some(formatted) = formatter::format(&format_path, &format_text)? {
                        return Ok(Some(formatted));
                    }
                    let Some(client) = client else { return Ok(None) };
                    client.sync_document(&format_path, &format_text);
                    let edits = client.format_document(&format_path, tab_size, true)?;
                    Ok((!edits.is_empty()).then(|| text_edits::apply_text_edits(&format_text, &edits)))
                })
                .await;
            this.update_in(cx, |pane, window, cx| match formatted {
                Ok(Some(new_text)) if editor.read(cx).value().to_string() == text && new_text != text => {
                    let cursor = editor.read(cx).cursor_position();
                    editor.update(cx, |editor, cx| {
                        editor.set_value(new_text, window, cx);
                        editor.set_cursor_position(cursor, window, cx);
                    });
                    pane.color_brackets(editor.entity_id(), cx);
                }
                Ok(_) => {}
                Err(message) => {
                    pane.notice = Some(message);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn format_after_save(&mut self, editor_id: EntityId, path: PathBuf, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.format_via_host(editor_id, FormatPurpose::AfterSave, window, cx) {
            return;
        }
        self.format_after_save_without_host(editor_id, path, text, window, cx);
    }

    pub(super) fn format_after_save_without_host(&mut self, editor_id: EntityId, path: PathBuf, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if formatter::formatter_for(&path) == formatter::Formatter::None {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let (format_path, format_text) = (path.clone(), text.clone());
            let formatted = cx.background_executor().spawn(async move { formatter::format(&format_path, &format_text) }).await;
            this.update_in(cx, |pane, window, cx| pane.apply_formatted(editor_id, &text, formatted, window, cx)).ok();
        })
        .detach();
    }

    /// Puts Prettier's text in the editor and on disk, unless the user typed since the save.
    pub(super) fn apply_formatted(&mut self, editor_id: EntityId, original: &str, formatted: Result<Option<String>, String>, window: &mut Window, cx: &mut Context<Self>) {
        let formatted = match formatted {
            Ok(Some(text)) => text,
            Ok(None) => return,
            Err(message) => {
                self.notice = Some(message);
                cx.notify();
                return;
            }
        };
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if formatted == original || file.editor.read(cx).value().to_string() != original {
            return;
        }
        if is_outside_change(file.seen_modified, modified_time(&file.path)) {
            self.notice = Some(format!("{} changed on disk while formatting, so the formatted text was not saved", file.path.display()));
            cx.notify();
            return;
        }
        if let Err(error) = crate::atomic_write::write_atomic(&file.path, &text_encoding::encode(&formatted, file.encoding)) {
            self.notice = Some(format!("could not save formatted {}: {error}", file.path.display()));
            cx.notify();
            return;
        }
        file.seen_modified = modified_time(&file.path);
        file.revision += 1;
        file.saved_text = formatted.clone();
        file.dirty = false;
        recovery::clear(&file.path);
        self.last_recovery_save.remove(&file.path);
        let cursor = file.editor.read(cx).cursor_position();
        file.editor.update(cx, |editor, cx| {
            editor.set_value(formatted, window, cx);
            editor.set_cursor_position(cursor, window, cx);
        });
        if let Some(server) = &file.server {
            server.client.save_document(&file.path, &file.saved_text);
        }
        self.color_brackets(editor_id, cx);
        self.report_host_saved(editor_id, cx);
        cx.notify();
    }

    /// The host's formatting is already in the editor: writes it to disk and marks the tab saved.
    pub(super) fn persist_host_formatted(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if is_outside_change(file.seen_modified, modified_time(&file.path)) {
            self.notice = Some(format!("{} changed on disk while formatting, so the formatted text was not saved", file.path.display()));
            cx.notify();
            return;
        }
        let formatted = file.editor.read(cx).value().to_string();
        if let Err(error) = crate::atomic_write::write_atomic(&file.path, &text_encoding::encode(&formatted, file.encoding)) {
            self.notice = Some(format!("could not save formatted {}: {error}", file.path.display()));
            cx.notify();
            return;
        }
        file.seen_modified = modified_time(&file.path);
        file.revision += 1;
        file.saved_text = formatted;
        file.dirty = false;
        recovery::clear(&file.path);
        self.last_recovery_save.remove(&file.path);
        if let Some(server) = &file.server {
            server.client.save_document(&file.path, &file.saved_text);
        }
        self.report_host_saved(editor_id, cx);
        cx.notify();
    }

    /// "src/app/cart.php › Cart › add": the path from the project root, then the symbols around the cursor.
    pub fn location_label(&mut self, cx: &App) -> Option<String> {
        self.refresh_crumb_symbols(cx);
        let file = self.files.get(self.active)?;
        let root = breadcrumbs::crumb_root(&file.path, &self.project_root);
        let mut label = breadcrumbs::path_parts(&file.path, &root).join("/");
        if let Some((_, _, symbols)) = self.crumb_symbols.as_ref().filter(|(path, _, _)| *path == file.path) {
            for symbol in symbols {
                label.push_str(" › ");
                label.push_str(symbol);
            }
        }
        Some(label)
    }

    pub(super) fn refresh_crumb_symbols(&mut self, cx: &App) {
        let Some(file) = self.files.get(self.active) else { return };
        if markdown_view::is_markdown(&file.path) {
            self.crumb_symbols = None;
            return;
        }
        let line = file.editor.read(cx).cursor_position().line;
        if self.crumb_symbols.as_ref().is_some_and(|(path, cached_line, _)| *path == file.path && *cached_line == line) {
            return;
        }
        let text = file.editor.read(cx).value();
        self.crumb_symbols = Some((file.path.clone(), line, breadcrumbs::enclosing_symbols(&text, line as usize)));
    }
}
