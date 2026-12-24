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
        for (idx, other) in self.files.iter().enumerate() {
            if idx != index
                && let Some(media) = &other.media
            {
                media.update(cx, |media, _| media.set_inactive());
            }
        }
        file.editor.update(cx, |editor, cx| editor.focus(window, cx));
        self.report_host_editors(cx);
        cx.notify();
    }

    /// Opens `path` in a new tab, or shows its tab when it is already open.
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some(index) = self.files.iter().position(|file| file.path == path) {
            self.set_active(index, window, cx);
            return Ok(());
        }
        self.record_nav_position(cx);

        if let Some(kind) = media_view::detect(&path) {
            if self.preview_tabs {
                if let Some(old_preview) = self.files.iter().position(|file| file.preview && !file.dirty) {
                    self.close_inner(old_preview, false, cx);
                }
            }
            self.open_media_tab(path, kind, window, cx);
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

    /// Opens a media or hex preview tab, subscribing to source-view requests (e.g. SVG "Source").
    fn open_media_tab(&mut self, path: PathBuf, kind: media_view::MediaKind, window: &mut Window, cx: &mut Context<Self>) {
        self.push_file(path.clone(), String::new(), "text", true, window, cx);
        let media = cx.new(|cx| media_view::MediaView::new(path.clone(), kind, window, cx));
        let sub = cx.subscribe_in(&media, window, |this, _, event: &media_view::MediaEvent, window, cx| {
            let media_view::MediaEvent::OpenAsText(path) = event;
            this.open_as_text(path.clone(), window, cx);
        });
        if let Some(file) = self.files.last_mut() {
            file.media = Some(media);
            file._media_sub = Some(sub);
            file.preview = self.preview_tabs;
            file.read_only = true;
        }
        if matches!(kind, media_view::MediaKind::Image | media_view::MediaKind::Svg) {
            self.start_file_watch(cx);
        }
        cx.notify();
    }

    /// Switches an SVG media tab into its text editor tab in place.
    fn open_as_text(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.files.iter().position(|file| file.path == path && file.is_media()) {
            self.close_inner(index, false, cx);
        }
        self.push_loading_file(path, window, cx);
        if let Some(file) = self.files.last_mut() {
            file.preview = false;
        }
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
            let result = cx.background_spawn(async move { load_tab_file(&read_path) }).await;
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

    /// Swaps the "Loading…" tab for the real editor (or Hex media viewer), in the same place, and applies a waiting caret.
    pub(super) fn finish_loading(&mut self, path: PathBuf, result: Result<TabLoad, String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.files.iter().position(|file| file.path == path && file.loading) else { return };
        let was_active = self.active == index;
        let (preview, pinned, position) = (self.files[index].preview, self.files[index].pinned, self.files[index].pending_position);
        self.files.remove(index);
        if self.active > index {
            self.active -= 1;
        }
        let loaded = match result {
            Ok(TabLoad::Text(loaded)) => loaded,
            Ok(TabLoad::Binary) => {
                let previous_active = self.active;
                self.open_media_tab(path, media_view::MediaKind::Hex, window, cx);
                let file = self.files.pop().expect("media tab just pushed");
                self.files.insert(index, file);
                self.files[index].preview = preview;
                self.files[index].pinned = pinned;
                let shown = if was_active { index } else if previous_active >= index { previous_active + 1 } else { previous_active };
                self.set_active(shown, window, cx);
                cx.notify();
                return;
            }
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
            let position = text_edits::lsp_to_editor_position_rope(editor.text(), position);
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
        let indent = if is_heavy(&text) { None } else { crate::indent_detect::detect(&text) };
        let (soft_wrap, tab, show_whitespace) = (self.soft_wrap, self.tab_for(indent), self.show_whitespace);
        let indent_guides = self.options.indent_guides;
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
                .indent_guides(indent_guides)
                .folding(true)
                .searchable(true)
                .replaceable(true)
                .soft_wrap(soft_wrap)
                .tab_size(tab)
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
            this.schedule_occurrences(editor.entity_id(), cx);
            this.report_host_editors(cx);
        });
        let new_editor_id = editor.entity_id();
        let server_path: SharedPath = Rc::new(RefCell::new(path.clone()));
        let server = if read_only || large { None } else { self.attach_server(&path, &saved_text, &editor, &server_path, cx) };
        if markdown_view::is_markdown(&path) {
            self.start_markdown_watch(cx);
        }
        if !read_only {
            self.start_file_watch(cx);
            // Also picks up extension problems and providers once the extension host runs.
            self.start_diagnostics_poll(cx);
        }
        self.files.push(OpenFile {
            markdown_view: false,
            media: None,
            _media_sub: None,
            encoding: TextEncoding::default(),
            revision: 0,
            seen_modified,
            path,
            server_path,
            editor,
            server,
            shown_diagnostics: 0,
            host_features: false,
            _sync_task: Task::ready(()),
            saved_text,
            dirty: false,
            read_only,
            bracket_colors: None,
            bracket_guide: Default::default(),
            occurrences: Default::default(),
            bookmarks: Default::default(),
            indent,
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
        let link = match self.servers.attach(path, &self.project_root) {
            Ok(Some(attached)) => {
                attached.client.open_document(path, attached.language_id, text);
                let html = self.attach_html_companion(path, text);
                lsp_bridge::install_providers(editor, attached.client.clone(), server_path.clone(), html.clone(), self.project_root.clone(), cx.weak_entity(), cx);
                self.start_diagnostics_poll(cx);
                self.start_idle_check(cx);
                Some(ServerLink { client: attached.client, language_id: attached.language_id, html })
            }
            Ok(None) => {
                lsp_bridge::install_path_links(editor, server_path.clone(), self.project_root.clone(), cx.weak_entity(), cx);
                None
            }
            Err(note) => {
                self.notice = Some(note);
                lsp_bridge::install_path_links(editor, server_path.clone(), self.project_root.clone(), cx.weak_entity(), cx);
                None
            }
        };
        crate::sql_completion::install(editor, path, cx);
        link
    }

    /// A .php template also gets the HTML server, for HTML, CSS and JS completion and hover outside its PHP blocks.
    fn attach_html_companion(&mut self, path: &Path, text: &str) -> Option<lsp_bridge::HtmlCompanion> {
        if !crate::embedded_regions::is_php(path) {
            return None;
        }
        let companion_path = crate::embedded_regions::html_companion_path(path);
        let attached = self.servers.attach(&companion_path, &self.project_root).ok().flatten()?;
        attached.client.open_document(&companion_path, "html", &crate::embedded_regions::html_view(text));
        Some(lsp_bridge::HtmlCompanion { client: attached.client, path: companion_path })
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
        let text = file.editor.read(cx).text().clone();
        let path = file.path.clone();
        let client = server.client.clone();
        cx.background_executor().spawn(async move {
            client.sync_document(&path, &text.to_string());
        }).detach();
    }
}
