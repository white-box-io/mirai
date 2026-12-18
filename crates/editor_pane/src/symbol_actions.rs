//! Language server commands on the symbol under the cursor: references, rename, code actions, workspace edits.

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
    request: SymbolRequest,
    _events: Subscription,
}

pub fn render_rename_box(rename: &RenameBox, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    v_flex()
        .absolute()
        .top_2()
        .right_16()
        .w(px(280.))
        .p_2()
        .gap_1()
        .occlude()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow_md()
        .child(div().text_xs().text_color(theme.muted_foreground).child(format!("Rename {}: Enter to apply, Esc to cancel", rename.request.word)))
        .child(Input::new(&rename.input))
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

    /// Runs one of the editor's own actions (go to definition, quick fix) on the shown file, if a server is running for it.
    fn run_editor_action(&mut self, action: Box<dyn Action>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| file.server.is_some() && !file.read_only) else { return };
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
        let Some(request) = self.symbol_request(cx) else { return };
        let root = self.project_root.clone();
        let symbol = request.word.clone();
        self.symbol_task = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_executor().spawn(async move { reference_rows(&request, &root) }).await;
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
        let Some(request) = self.symbol_request(cx) else { return };
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| {
            input.set_value(request.word.clone(), window, cx);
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
        self.overlay = Some(Overlay::Rename(RenameBox { input, request, _events: events }));
        cx.notify();
    }

    fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Rename(rename)) = self.overlay.take() else { return };
        let new_name = rename.input.read(cx).value().trim().to_string();
        let request = rename.request;
        if let Some(file) = self.files.get(self.active) {
            file.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
        if new_name.is_empty() || new_name == request.word {
            return;
        }
        let old_name = request.word.clone();
        let renamed_to = new_name.clone();
        self.symbol_task = Some(cx.spawn_in(window, async move |this, cx| {
            let reply = cx
                .background_executor()
                .spawn(async move {
                    request.sync();
                    request.client.rename(&request.path, request.position, &new_name)
                })
                .await;
            this.update_in(cx, |pane, window, cx| pane.apply_rename_reply(reply, (old_name, renamed_to), window, cx)).ok();
        }));
    }

    fn apply_rename_reply(&mut self, reply: Result<Option<WorkspaceEdit>, String>, names: (String, String), window: &mut Window, cx: &mut Context<Self>) {
        match reply {
            Ok(Some(edit)) => self.preview_rename(edit, names, window, cx),
            Ok(None) => self.say("The server has nothing to rename here", cx),
            Err(message) => self.say(format!("Rename failed: {message}"), cx),
        }
    }

    fn preview_rename(&mut self, edit: WorkspaceEdit, names: (String, String), window: &mut Window, cx: &mut Context<Self>) {
        let files = file_edits(&edit);
        if files.is_empty() {
            self.say("The server sent no changes", cx);
            return;
        }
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
                        .child(DialogClose::new().child(Button::new("rename-preview-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("rename-preview-apply").label("Apply").primary())),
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

    fn open_index(&self, path: &Path) -> Option<usize> {
        let wanted = normalize_path(path);
        self.files.iter().position(|file| !file.read_only && normalize_path(&file.path) == wanted)
    }

    fn confirm_closed_files(&mut self, files: Vec<FileEdit>, closed: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let detail = format!("This also changes {} not open in an editor, and saves {} to disk: {}.", count_label(closed.len(), "file", "files"), if closed.len() == 1 { "it" } else { "them" }, closed.join(", "));
        let files = Rc::new(files);
        let pane = cx.entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let (pane, files) = (pane.clone(), files.clone());
            dialog
                .title("Change other files")
                .child(v_flex().gap_2().child(div().text_sm().child(detail.clone())))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("workspace-edit-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("workspace-edit-apply").label("Apply").primary())),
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
