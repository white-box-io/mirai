use super::*;

const LOADING_NOTE_DELAY: std::time::Duration = std::time::Duration::from_millis(120);

impl EditorPane {
    pub fn set_active(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index != self.active && index < self.files.len() {
            self.record_nav_position(cx);
        }
        let Some(file) = self.files.get(index) else { return };
        if index != self.active {
            self.overlay = None;
        }
        self.active = index;
        file.editor.update(cx, |editor, cx| editor.focus(window, cx));
        cx.notify();
    }

    /// Opens `path` in a new tab, or shows its tab when it is already open.
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some(index) = self.files.iter().position(|file| file.path == path) {
            self.set_active(index, window, cx);
            return Ok(());
        }
        self.record_nav_position(cx);

        // Check if it's an image - open as image preview
        if image_view::is_image(&path) || image_view::is_svg(&path) {
            // Create empty editor for the image (we'll render it differently)
            self.push_file(path.clone(), String::new(), "text", false, window, cx);
            if let Some(file) = self.files.last_mut() {
                file.image_view = true;
                file.preview = self.preview_tabs;
                file.read_only = true;
            }
            self.read_image_info(path, window, cx);
            return Ok(());
        }

        if self.preview_tabs {
            if let Some(old_preview) = self.files.iter().position(|file| file.preview && !file.dirty) {
                self.close_inner(old_preview, false, cx);
            }
        }
        self.push_loading_file(path, window, cx);
        let preview = self.preview_tabs;
        if let Some(file) = self.files.last_mut() {
            file.preview = preview;
        }
        Ok(())
    }

    /// Reads an image's size on a background thread; the tab shows the picture meanwhile.
    fn read_image_info(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let info_path = path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let info = cx.background_spawn(async move { image_view::read_info(&info_path) }).await;
            this.update(cx, |pane, cx| {
                if let Some(file) = pane.files.iter_mut().find(|file| file.image_view && file.path == path) {
                    file.image_info = Some(info);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// A "Loading…" tab shown at once; the file is read on a background thread (size check included).
    pub(super) fn push_loading_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.push_stamped_file(path.clone(), String::new(), "text", true, (0, None), window, cx);
        if let Some(file) = self.files.last_mut() {
            file.loading = true;
        }
        self.show_loading_note_when_slow(path.clone(), cx);
        let read_path = path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_spawn(async move { load_text_file(&read_path) }).await;
            this.update_in(cx, |pane, window, cx| pane.finish_loading(path, result, window, cx)).ok();
        })
        .detach();
    }

    fn show_loading_note_when_slow(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LOADING_NOTE_DELAY).await;
            this.update(cx, |pane, cx| {
                let Some(file) = pane.files.iter_mut().find(|file| file.path == path && file.loading) else { return };
                file.loading_note_shown = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Swaps the "Loading…" tab for the real editor, in the same place, and applies a waiting caret.
    pub(super) fn finish_loading(&mut self, path: PathBuf, result: Result<LoadedFile, String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.files.iter().position(|file| file.path == path && file.loading) else { return };
        let was_active = self.active == index;
        let (preview, pinned, position) = (self.files[index].preview, self.files[index].pinned, self.files[index].pending_position);
        self.files.remove(index);
        if self.active > index {
            self.active -= 1;
        }
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(message) => {
                self.active = self.active.min(self.files.len().saturating_sub(1));
                self.notice = Some(message);
                cx.notify();
                return;
            }
        };
        let previous_active = self.active;
        let language = language::name_for(&path);
        let encoding = loaded.encoding;
        self.push_stamped_file(path, loaded.text, language, false, (loaded.size, loaded.modified), window, cx);
        let file = self.files.pop().expect("file just pushed");
        self.files.insert(index, file);
        self.files[index].encoding = encoding;
        self.files[index].preview = preview;
        self.files[index].pinned = pinned;
        self.reserve_git_mark_strip(index, cx);
        self.apply_recovered_text(index, window, cx);
        self.sync_host_documents(cx);
        let shown = if was_active { index } else if previous_active >= index { previous_active + 1 } else { previous_active };
        self.set_active(shown, window, cx);
        if let Some(position) = position {
            self.place_cursor(index, position, window, cx);
        }
        cx.notify();
    }

    pub(super) fn place_cursor(&mut self, index: usize, position: Position, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(index) else { return };
        file.editor.update(cx, |editor, cx| {
            let position = text_edits::lsp_to_editor_position(&editor.value(), position);
            editor.set_cursor_position(position, window, cx);
        });
    }

    /// Opens `path` and puts the cursor at `position` (go to definition into another file).
    pub fn open_at(&mut self, path: PathBuf, position: Option<Position>, window: &mut Window, cx: &mut Context<Self>) {
        self.record_nav_position(cx);
        if let Err(message) = self.open(path, window, cx) {
            self.notice = Some(message);
            cx.notify();
            return;
        }
        let Some(position) = position else { return };
        let active = self.active;
        match self.files.get_mut(active) {
            Some(file) if file.loading => file.pending_position = Some(position),
            Some(_) => self.place_cursor(active, position, window, cx),
            None => {}
        }
    }

    /// Opens `path` and jumps to the 1-based `line` (a link from a thread).
    pub fn open_at_line(&mut self, path: PathBuf, line: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        let position = line.map(|line| Position::new(line.saturating_sub(1), 0));
        self.open_at(path, position, window, cx);
    }

    /// A read-only tab that is not a file on disk (a server diff). Shows its tab again when already open.
    pub fn open_text(&mut self, name: PathBuf, text: String, language: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.files.iter().position(|file| file.path == name) {
            self.files.remove(index);
        }
        self.push_file(name, text, language, true, window, cx);
    }

    pub(super) fn push_file(&mut self, path: PathBuf, text: String, language: &'static str, read_only: bool, window: &mut Window, cx: &mut Context<Self>) {
        let file_size = std::fs::metadata(&path).map(|metadata| metadata.len()).unwrap_or(0);
        let modified = modified_time(&path);
        self.push_stamped_file(path, text, language, read_only, (file_size, modified), window, cx);
    }

    /// `stamp` is the file's size and modified time, taken by whoever read the file.
    pub(super) fn push_stamped_file(&mut self, path: PathBuf, text: String, language: &'static str, read_only: bool, stamp: (u64, Option<std::time::SystemTime>), window: &mut Window, cx: &mut Context<Self>) {
        let (file_size, seen_modified) = stamp;
        let (soft_wrap, tab_size, show_whitespace) = (self.soft_wrap, self.tab_size, self.show_whitespace);
        let large = !read_only && text.len() as u64 > MAX_FILE_BYTES;
        let very_large = large && (text.len() as u64).max(file_size) > VERY_LARGE_FILE_BYTES;
        let language = if large { "text" } else { language };
        let heavy = is_heavy(&text);
        let text_length = text.len();
        let (editor_text, saved_text) = if very_large { (text, String::new()) } else { (text.clone(), text) };
        let soft_wrap = soft_wrap && !heavy;
        let editor = cx.new(|cx| {
            crate::textmate_highlighter::new_editor_state(window, cx)
                .language(language)
                .line_number(true)
                .indent_guides(true)
                .folding(true)
                .searchable(true)
                .replaceable(true)
                .soft_wrap(soft_wrap)
                .tab_size(TabSize { tab_size, hard_tabs: false })
                .show_whitespaces(show_whitespace)
                .context_menu(false)
                .default_value(editor_text)
        });
        let subscription = cx.subscribe_in(&editor, window, |this, editor, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.refresh_dirty(editor.entity_id(), cx);
                this.schedule_server_sync(editor.entity_id(), cx);
                this.close_typed_tag(editor.entity_id(), window, cx);
                this.mirror_linked_tag(editor.entity_id(), window, cx);
                this.update_signature_help(editor.entity_id(), cx);
                this.schedule_bracket_colors(editor.entity_id(), cx);
                this.on_text_changed(editor.entity_id(), cx);
                this.schedule_side_preview(editor.entity_id(), cx);
                this.schedule_inlay_hints(editor.entity_id(), cx);
            }
        });
        let edits_subscription = cx.subscribe(&editor, |this, editor, event: &gpui_component::input::InputEditsEvent, _cx| this.on_host_edits(editor.entity_id(), event));
        let subscription = Subscription::join(subscription, edits_subscription);
        let cursor_watch = cx.observe(&editor, |this, editor, cx| {
            this.notify_if_status_changed(cx);
            this.update_bracket_guide(editor.entity_id(), cx);
            this.watch_linked_tag(editor.entity_id(), cx);
        });
        let new_editor_id = editor.entity_id();
        let server_path: SharedPath = Rc::new(RefCell::new(path.clone()));
        let server = if read_only || large { None } else { self.attach_server(&path, &saved_text, &editor, &server_path, cx) };
        if markdown_view::is_markdown(&path) {
            self.start_markdown_watch(cx);
        }
        if !read_only {
            self.start_file_watch(cx);
        }
        let is_pdf = pdf_view::is_pdf(&path);
        let is_audio = audio_view::is_audio(&path);
        self.files.push(OpenFile {
            markdown_view: false,
            image_view: false,
            encoding: TextEncoding::default(),
            revision: 0,
            image_info: None,
            is_pdf,
            is_audio,
            file_size,
            seen_modified,
            path,
            server_path,
            editor,
            server,
            shown_diagnostics: 0,
            _sync_task: Task::ready(()),
            saved_text,
            dirty: false,
            read_only,
            bracket_colors: None,
            bracket_guide: Default::default(),
            linked_tag: None,
            git: Default::default(),
            agent_flash: Default::default(),
            host_doc: None,
            last_length: text_length,
            preview: false,
            pinned: false,
            large_readonly: large,
            very_large,
            heavy,
            loading: false,
            loading_note_shown: false,
            pending_position: None,
            bracket_task: Task::ready(()),
            inlay_task: Task::ready(()),
            edited_at: None,
            _subscription: subscription,
            _cursor_watch: cursor_watch,
        });
        self.set_active(self.files.len() - 1, window, cx);
        self.color_brackets(new_editor_id, cx);
        self.refresh_git_marks(new_editor_id, std::time::Duration::from_millis(50), cx);
        self.schedule_inlay_hints(new_editor_id, cx);
    }

    pub(super) fn attach_server(&mut self, path: &Path, text: &str, editor: &Entity<EditorState>, server_path: &SharedPath, cx: &mut Context<Self>) -> Option<ServerLink> {
        match self.servers.attach(path, &self.project_root) {
            Ok(Some(attached)) => {
                attached.client.open_document(path, attached.language_id, text);
                lsp_bridge::install_providers(editor, attached.client.clone(), server_path.clone(), cx.weak_entity(), cx);
                self.start_diagnostics_poll(cx);
                self.start_idle_check(cx);
                Some(ServerLink { client: attached.client, language_id: attached.language_id })
            }
            Ok(None) => {
                self.watch_extension_preparation(cx);
                None
            }
            Err(note) => {
                self.notice = Some(note);
                self.watch_extension_preparation(cx);
                None
            }
        }
    }

    fn watch_extension_preparation(&mut self, cx: &mut Context<Self>) {
        if self.extension_task.is_some() || !self.servers.is_preparing_extension_server() {
            return;
        }
        self.extension_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EXTENSION_POLL).await;
                let still_preparing = this.update(cx, |pane, cx| pane.attach_prepared_servers(cx));
                if !still_preparing.unwrap_or(false) {
                    this.update(cx, |pane, _| pane.extension_task = None).ok();
                    break;
                }
            }
        }));
    }

    /// Attaches finished extension servers to the files already open. True while one is still preparing.
    fn attach_prepared_servers(&mut self, cx: &mut Context<Self>) -> bool {
        let waiting: Vec<(EntityId, PathBuf, Entity<EditorState>, SharedPath)> = self
            .files
            .iter()
            .filter(|file| file.server.is_none() && !file.read_only && !file.large_readonly)
            .map(|file| (file.editor.entity_id(), file.path.clone(), file.editor.clone(), file.server_path.clone()))
            .collect();
        for (editor_id, path, editor, server_path) in waiting {
            let text = editor.read(cx).value().to_string();
            let Some(link) = self.attach_server(&path, &text, &editor, &server_path, cx) else { continue };
            self.notice = Some(format!("{} is ready", link.client.name()));
            if let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) {
                file.server = Some(link);
            }
            cx.notify();
        }
        cx.notify();
        self.servers.is_preparing_extension_server()
    }

    /// Sends the new text to the server once typing pauses.
    pub(super) fn schedule_server_sync(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if file.server.is_none() {
            return;
        }
        file._sync_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SYNC_DELAY).await;
            this.update(cx, |pane, cx| pane.sync_server_text(editor_id, cx)).ok();
        });
    }

    pub(super) fn sync_server_text(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter().find(|file| file.editor.entity_id() == editor_id) else { return };
        let Some(server) = &file.server else { return };
        server.client.sync_document(&file.path, &file.editor.read(cx).value());
    }
}
