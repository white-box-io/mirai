//! Language server commands on the symbol under the cursor: references, rename, code actions, workspace edits.
//! References and rename ask a VS Code extension first when one provides them for the file (`host_symbols`).

use crate::host_symbols::{host_reference_rows, host_rename, host_serves};
use crate::references::{self, MAX_REFERENCES, ReferenceList, ReferenceRow};
use crate::rename_preview::{MAX_PREVIEW_LINES, build_preview, limit_lines, preview_body};
use crate::text_edits::{FileEdit, apply_text_edits, file_edits, offset_to_position_rope};
use crate::{EditorPane, Overlay};
use gpui_component::input::{GoToDefinition, Input, InputEvent, InputState, Rope, RopeExt as _, ToggleCodeActions};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use gpui_kit::*;
use lsp_client::{LspClient, normalize_path};
use lsp_types::{Position, TextEdit, WorkspaceEdit};
use vscode_exthost::features::registry::ProviderKind;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// The file, text and cursor a server request is made for; the text stays a rope
/// (cheap clone on the UI thread) and becomes a string only in the background request.
pub struct SymbolRequest {
    pub(crate) client: Arc<LspClient>,
    pub(crate) path: PathBuf,
    text: Rope,
    pub(crate) position: Position,
    pub(crate) word: String,
}

impl SymbolRequest {
    pub(crate) fn sync(&self) {
        self.client.sync_document(&self.path, &self.text.to_string());
    }
}

pub struct RenameBox {
    pub input: Entity<InputState>,
    word: String,
    /// The file and position, when an extension renames in this file.
    host: Option<(PathBuf, Position)>,
    server: Option<SymbolRequest>,
    _events: Subscription,
}

pub fn render_rename_box(rename: &RenameBox, cx: &App) -> impl IntoElement + use<> {
    ui::kit::menu::popover_surface(cx)
        .absolute()
        .top_2()
        .right_16()
        .w(px(280.))
        .p_2()
        .gap_1()
        .occlude()
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(format!("Rename {}: Enter to apply, Esc to cancel", rename.word)))
        .child(Input::new(&rename.input).h(px(28.)))
}

impl EditorPane {
    pub(crate) fn symbol_request(&self, cx: &App) -> Option<SymbolRequest> {
        let file = self.files.get(self.active).filter(|file| !file.read_only)?;
        let server = file.server.as_ref()?;
        let state = file.editor.read(cx);
        let text = state.text();
        let offset = state.cursor();
        let word = word_at_rope(text, offset)?;
        let position = offset_to_position_rope(text, offset);
        Some(SymbolRequest { client: server.client.clone(), path: file.server_path.borrow().clone(), text: text.clone(), position, word })
    }

    /// The shown file, cursor position and word, when a running extension provides `kind` for the file.
    fn host_symbol_target(&self, kind: ProviderKind, cx: &App) -> Option<(PathBuf, Position, String)> {
        let file = self.files.get(self.active).filter(|file| !file.read_only && file.host_doc.is_some())?;
        if !host_serves(&file.path, kind) {
            return None;
        }
        let state = file.editor.read(cx);
        let (text, offset) = (state.text(), state.cursor());
        let word = word_at_rope(text, offset)?;
        Some((file.path.clone(), offset_to_position_rope(text, offset), word))
    }

    pub(crate) fn say(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = Some(message.into());
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.take().is_none() {
            return;
        }
        if let Some(file) = self.files.get(self.active) {
            file.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    /// Runs one of the editor's own actions (go to definition, quick fix) on the shown file, if a server or an
    /// extension serves it.
    fn run_editor_action(&mut self, action: Box<dyn Action>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| (file.server.is_some() || file.host_features) && !file.read_only) else { return };
        file.editor.update(cx, |editor, cx| editor.focus(window, cx));
        window.dispatch_action(action, cx);
    }

    pub fn go_to_definition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_nav_position(cx);
        self.run_editor_action(Box::new(GoToDefinition), window, cx);
    }

    pub fn show_quick_fixes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_editor_action(Box::new(ToggleCodeActions), window, cx);
    }

    pub fn find_references(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.host_symbol_target(ProviderKind::References, cx);
        let server = self.symbol_request(cx);
        let symbol = match (&host, &server) {
            (Some((_, _, word)), _) => word.clone(),
            (None, Some(request)) => request.word.clone(),
            (None, None) => return,
        };
        let root = self.project_root.clone();
        self.symbol_task = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    if let Some((path, position, _)) = host {
                        let (count, rows) = host_reference_rows(&path, position, &root);
                        if count > 0 || server.is_none() {
                            return Ok((count, rows));
                        }
                    }
                    match server {
                        Some(request) => reference_rows(&request, &root),
                        None => Ok((0, Vec::new())),
                    }
                })
                .await;
            this.update_in(cx, |pane, _, cx| pane.show_references(symbol, found, cx)).ok();
        }));
    }

    fn show_references(&mut self, symbol: String, found: Result<(usize, Vec<ReferenceRow>), String>, cx: &mut Context<Self>) {
        match found {
            Ok((0, _)) => self.say(format!("No references to {symbol}"), cx),
            Ok((count, rows)) => {
                self.overlay = Some(Overlay::References(ReferenceList::new(symbol, count, rows)));
                cx.notify();
            }
            Err(message) => self.say(format!("References failed: {message}"), cx),
        }
    }

    pub fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.host_symbol_target(ProviderKind::Rename, cx);
        let server = self.symbol_request(cx);
        let word = match (&host, &server) {
            (Some((_, _, word)), _) => word.clone(),
            (None, Some(request)) => request.word.clone(),
            (None, None) => return,
        };
        let host = host.map(|(path, position, _)| (path, position));
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| {
            input.set_value(word.clone(), window, cx);
            input.select_all(window, cx);
        });
        let focus_input = input.clone();
        window.defer(cx, move |window, cx| focus_input.read(cx).focus_handle(cx).focus(window, cx));
        let events = cx.subscribe_in(&input, window, |pane, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => pane.finish_rename(window, cx),
            InputEvent::Blur => {
                pane.overlay = None;
                cx.notify();
            }
            _ => {}
        });
        self.overlay = Some(Overlay::Rename(RenameBox { input, word, host, server, _events: events }));
        cx.notify();
    }

    fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Rename(rename)) = self.overlay.take() else { return };
        let new_name = rename.input.read(cx).value().trim().to_string();
        let RenameBox { word, host, server, .. } = rename;
        if let Some(file) = self.files.get(self.active) {
            file.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
        if new_name.is_empty() || new_name == word {
            return;
        }
        let names = (word, new_name.clone());
        self.symbol_task = Some(cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { rename_edits(host, server, &new_name) }).await;
            this.update_in(cx, |pane, window, cx| pane.apply_rename_reply(reply, names, window, cx)).ok();
        }));
    }

    fn apply_rename_reply(&mut self, reply: Result<Vec<FileEdit>, String>, names: (String, String), window: &mut Window, cx: &mut Context<Self>) {
        match reply {
            Ok(files) if files.is_empty() => self.say("Nothing to rename here", cx),
            Ok(files) => self.preview_rename(files, names, window, cx),
            Err(message) => self.say(format!("Rename failed: {message}"), cx),
        }
    }

    fn preview_rename(&mut self, files: Vec<FileEdit>, names: (String, String), window: &mut Window, cx: &mut Context<Self>) {
        let mut texts: HashMap<PathBuf, String> = HashMap::new();
        let mut closed_paths = Vec::new();
        for file in &files {
            match self.open_index(&file.path) {
                Some(index) => {
                    texts.insert(file.path.clone(), self.files[index].editor.read(cx).value().to_string());
                }
                None => closed_paths.push(file.path.clone()),
            }
        }
        self.symbol_task = Some(cx.spawn_in(window, async move |this, cx| {
            let disk_texts = cx.background_executor().spawn(async move { read_texts(closed_paths) }).await;
            texts.extend(disk_texts);
            this.update_in(cx, |pane, window, cx| pane.show_rename_preview(files, &texts, names, window, cx)).ok();
        }));
    }

    fn show_rename_preview(&mut self, files: Vec<FileEdit>, texts: &HashMap<PathBuf, String>, names: (String, String), window: &mut Window, cx: &mut Context<Self>) {
        let (shown, hidden) = limit_lines(build_preview(&files, texts), MAX_PREVIEW_LINES);
        if shown.is_empty() {
            self.say("The rename changes nothing", cx);
            return;
        }
        let (shown, files) = (Rc::new(shown), Rc::new(files));
        let (pane, root) = (cx.entity(), self.project_root.clone());
        let title = format!("Rename {} to {}", names.0, names.1);
        window.open_dialog(cx, move |dialog, _, cx| {
            let (pane, files) = (pane.clone(), files.clone());
            dialog
                .title(title.clone())
                .child(preview_body(&shown, hidden, &root, cx))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("rename-preview-cancel").label("Cancel").ghost().h(px(28.))))
                        .child(DialogAction::new().child(Button::new("rename-preview-apply").label("Apply").primary().h(px(28.)))),
                )
                .on_ok(move |_, window, cx| {
                    pane.update(cx, |pane, cx| pane.write_edits(&files, window, cx));
                    true
                })
        });
    }

    /// Edits open files in their editors (unsaved, undoable). Files not open are written to disk after one confirm.
    pub fn apply_workspace_edit(&mut self, edit: WorkspaceEdit, window: &mut Window, cx: &mut Context<Self>) {
        let files = file_edits(&edit);
        if files.is_empty() {
            self.say("The server sent no changes", cx);
            return;
        }
        let closed: Vec<String> = files.iter().filter(|file| self.open_index(&file.path).is_none()).map(|file| file_name(&file.path)).collect();
        if closed.is_empty() {
            self.write_edits(&files, window, cx);
        } else {
            self.confirm_closed_files(files, closed, window, cx);
        }
    }

    /// An extension's `workspace.applyEdit`: open files change in their editors (unsaved, undoable), others are
    /// written on disk, quietly and without a confirm, as VS Code does. False when it holds an edit that can't be read.
    pub fn apply_extension_edit(&mut self, edit: &serde_json::Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Ok(files) = crate::host_symbols::rename_file_edits(edit) else { return false };
        let mut closed: Vec<(PathBuf, Vec<TextEdit>)> = Vec::new();
        for file in &files {
            match self.open_index(&file.path) {
                Some(index) => self.edit_open_file(index, &file.edits, window, cx),
                None => closed.push((file.path.clone(), file.edits.clone())),
            }
        }
        if closed.is_empty() {
            return true;
        }
        let failures = write_closed_files(&closed);
        if let Some(failure) = failures.first() {
            self.say(format!("An extension's edit failed: {failure}"), cx);
        }
        failures.is_empty()
    }

    fn open_index(&self, path: &Path) -> Option<usize> {
        let wanted = normalize_path(path);
        self.files.iter().position(|file| !file.read_only && normalize_path(&file.path) == wanted)
    }

    fn confirm_closed_files(&mut self, files: Vec<FileEdit>, closed: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let detail = format!("This also changes {} not open in an editor, and saves {} to disk: {}.", count_label(closed.len(), "file", "files"), if closed.len() == 1 { "it" } else { "them" }, closed.join(", "));
        let files = Rc::new(files);
        let pane = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let (pane, files) = (pane.clone(), files.clone());
            dialog
                .title("Change other files")
                .child(v_flex().gap_2().child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(::theme::palette(cx).text_soft).child(detail.clone())))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("workspace-edit-cancel").label("Cancel").ghost().h(px(28.))))
                        .child(DialogAction::new().child(Button::new("workspace-edit-apply").label("Apply").primary().h(px(28.)))),
                )
                .on_ok(move |_, window, cx| {
                    pane.update(cx, |pane, cx| pane.write_edits(&files, window, cx));
                    true
                })
        });
    }

    fn write_edits(&mut self, files: &[FileEdit], window: &mut Window, cx: &mut Context<Self>) {
        let mut closed: Vec<(PathBuf, Vec<TextEdit>)> = Vec::new();
        for file in files {
            match self.open_index(&file.path) {
                Some(index) => self.edit_open_file(index, &file.edits, window, cx),
                None => closed.push((file.path.clone(), file.edits.clone())),
            }
        }
        if closed.is_empty() {
            self.say(edit_summary(files.len(), &[]), cx);
            return;
        }
        let total = files.len();
        cx.spawn(async move |this, cx| {
            let failures = cx.background_executor().spawn(async move { write_closed_files(&closed) }).await;
            this.update(cx, |pane, cx| pane.say(edit_summary(total, &failures), cx)).ok();
        })
        .detach();
    }

    fn edit_open_file(&mut self, index: usize, edits: &[TextEdit], window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.files[index].editor.clone();
        let text = editor.read(cx).value().to_string();
        let updated = apply_text_edits(&text, edits);
        if updated == text {
            return;
        }
        let cursor = editor.read(cx).cursor_position();
        editor.update(cx, |state, cx| {
            state.replace_all(updated, window, cx);
            state.set_cursor_position(cursor, window, cx);
        });
        let editor_id = editor.entity_id();
        self.refresh_dirty(editor_id, cx);
        self.schedule_server_sync(editor_id, cx);
    }
}

/// Rename edits from the extension first (its refusal is shown when no server can try), else from the server.
fn rename_edits(host: Option<(PathBuf, Position)>, server: Option<SymbolRequest>, new_name: &str) -> Result<Vec<FileEdit>, String> {
    if let Some((path, position)) = &host {
        match host_rename(path, *position, new_name) {
            Ok(files) if !files.is_empty() => return Ok(files),
            Err(reason) if server.is_none() => return Err(reason),
            _ => {}
        }
    }
    let Some(request) = server else { return Ok(Vec::new()) };
    request.sync();
    Ok(request.client.rename(&request.path, request.position, new_name)?.map(|edit| file_edits(&edit)).unwrap_or_default())
}

/// Where the symbol is used, grouped by file; the count is the number of places.
fn reference_rows(request: &SymbolRequest, root: &Path) -> Result<(usize, Vec<ReferenceRow>), String> {
    request.sync();
    let locations = request.client.references(&request.path, request.position)?;
    let places: Vec<(PathBuf, Position)> = locations
        .into_iter()
        .filter_map(|location| Some((lsp_client::uri_to_path(location.uri.as_str())?, location.range.start)))
        .take(MAX_REFERENCES)
        .collect();
    let count = places.len();
    let mut texts: HashMap<PathBuf, String> = HashMap::new();
    let rows = references::group_references(places, root, line_reader(&request.client, &mut texts));
    Ok((count, rows))
}

/// Gives the text of a line, from the server's copy of an open file or from disk; files are read once.
pub(crate) fn line_reader<'a>(client: &'a LspClient, texts: &'a mut HashMap<PathBuf, String>) -> impl FnMut(&Path, u32) -> String + 'a {
    move |path, line| {
        let text = texts.entry(path.to_path_buf()).or_insert_with(|| client.document_text(path).or_else(|| std::fs::read_to_string(path).ok()).unwrap_or_default());
        text.lines().nth(line as usize).unwrap_or_default().to_string()
    }
}

fn read_texts(paths: Vec<PathBuf>) -> Vec<(PathBuf, String)> {
    paths.into_iter().filter_map(|path| std::fs::read_to_string(&path).ok().map(|text| (path, text))).collect()
}

/// Applies the edits to files on disk; returns one message per file that failed.
fn write_closed_files(files: &[(PathBuf, Vec<TextEdit>)]) -> Vec<String> {
    let mut failures = Vec::new();
    for (path, edits) in files {
        let outcome = std::fs::read_to_string(path).and_then(|text| std::fs::write(path, apply_text_edits(&text, edits)));
        if let Err(error) = outcome {
            failures.push(format!("{}: {error}", file_name(path)));
        }
    }
    failures
}

fn edit_summary(total: usize, failures: &[String]) -> String {
    match failures.first() {
        None => format!("Changed {}", count_label(total, "file", "files")),
        Some(first) => format!("Changed {} of {}; failed: {first}", total - failures.len(), count_label(total, "file", "files")),
    }
}

fn count_label(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

/// The identifier the byte offset touches, read from the single rope line around the offset.
fn word_at_rope(text: &Rope, offset: usize) -> Option<String> {
    let point = text.offset_to_point(offset.min(text.len()));
    let line_text = text.slice_line(point.row).to_string();
    word_at(&line_text, point.column).map(str::to_string)
}

/// The identifier the byte offset touches (inside it or right after it).
fn word_at(text: &str, offset: usize) -> Option<&str> {
    let offset = offset.min(text.len());
    let start = text[..offset].char_indices().rev().take_while(|(_, character)| is_word_character(*character)).last().map_or(offset, |(index, _)| index);
    let end = text[offset..].char_indices().find(|(_, character)| !is_word_character(*character)).map_or(text.len(), |(index, _)| offset + index);
    (start < end).then(|| &text[start..end])
}

#[cfg(test)]
mod tests {
    use super::{edit_summary, word_at, write_closed_files};
    use lsp_types::{Position, Range, TextEdit};

    #[test]
    fn the_word_under_or_before_the_cursor_is_found() {
        let text = "let foo_bar = $baz;";
        assert_eq!(word_at(text, 6), Some("foo_bar"));
        assert_eq!(word_at(text, 11), Some("foo_bar"));
        assert_eq!(word_at(text, 4), Some("foo_bar"));
        assert_eq!(word_at(text, 14), Some("$baz"));
        assert_eq!(word_at(text, 12), None);
    }

    #[test]
    fn closed_files_are_rewritten_and_failures_are_named() {
        let folder = std::env::temp_dir().join(format!("mirai-edits-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.txt");
        std::fs::write(&file, "one two\n").unwrap();
        let edit = TextEdit { range: Range::new(Position::new(0, 4), Position::new(0, 7)), new_text: "2".to_string() };
        let missing = folder.join("missing.txt");
        let failures = write_closed_files(&[(file.clone(), vec![edit.clone()]), (missing, vec![edit])]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "one 2\n");
        assert_eq!(failures.len(), 1);
        assert!(failures[0].starts_with("missing.txt"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn summaries_count_files() {
        assert_eq!(edit_summary(1, &[]), "Changed 1 file");
        assert_eq!(edit_summary(3, &["x.rs: denied".to_string()]), "Changed 2 of 3 files; failed: x.rs: denied");
    }
}
