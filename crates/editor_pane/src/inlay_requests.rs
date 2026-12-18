//! Inlay hints (inferred types shown at line end) requested from the language server after typing settles.

use super::*;
use crate::text_edits::{offset_to_position, position_to_offset};
use gpui_component::input::{InlayHint, Rope};
use lsp_types::{InlayHintKind, Range};
use std::sync::Arc;

const INLAY_DEBOUNCE: Duration = Duration::from_millis(300);
const INLAY_RETRY_DELAY: Duration = Duration::from_secs(3);
const MAX_INLAY_ATTEMPTS: usize = 6;
const MAX_HINT_LINES: u32 = 5000;
/// Lenses that come without a title are resolved one by one; the rest wait for the next round.
const MAX_LENS_RESOLVES: usize = 40;

/// True while the server gave no hints and the attempts so far are below the limit.
fn should_retry(attempt: usize, got_hints: bool) -> bool {
    attempt < MAX_INLAY_ATTEMPTS && !got_hints
}

/// Everything needed to fetch a file's hints off the UI thread.
pub struct InlayRequest {
    client: Arc<LspClient>,
    server_path: PathBuf,
    text: Rope,
}

impl InlayRequest {
    /// The hints and code lenses as editor offsets, with the text length they were asked for.
    fn run(self) -> (usize, Vec<InlayHint>, Vec<InlayHint>) {
        let text = self.text.to_string();
        let length = text.len();
        self.client.sync_document(&self.server_path, &text);
        let hints = if self.client.has_inlay_hints() {
            let range = hint_range(&text);
            self.client.inlay_hints(&self.server_path, range).unwrap_or_default()
        } else {
            Vec::new()
        };
        let lenses = if self.client.has_code_lens() { self.code_lenses() } else { Vec::new() };
        (length, editor_hints(&text, &hints), lens_hints(&text, &lenses))
    }

    /// The file's code lenses, with titles filled in for the ones the server sent without.
    fn code_lenses(&self) -> Vec<lsp_types::CodeLens> {
        let mut lenses = self.client.code_lenses(&self.server_path).unwrap_or_default();
        let mut resolved = 0;
        for lens in lenses.iter_mut().filter(|lens| lens.command.is_none()) {
            if resolved == MAX_LENS_RESOLVES {
                break;
            }
            resolved += 1;
            if let Ok(full) = self.client.resolve_code_lens(lens) {
                *lens = full;
            }
        }
        lenses
    }
}

/// The whole document, or the first 5000 lines when it is longer.
fn hint_range(text: &str) -> Range {
    let line_count = text.matches('\n').count() as u32 + 1;
    let end = if line_count < MAX_HINT_LINES { offset_to_position(text, text.len()) } else { lsp_types::Position::new(MAX_HINT_LINES, 0) };
    Range::new(lsp_types::Position::new(0, 0), end)
}

fn is_type_hint(hint: &lsp_types::InlayHint) -> bool {
    hint.kind.is_none() || hint.kind == Some(InlayHintKind::TYPE)
}

/// (line, UTF-16 character, shown text) of each type hint. Parameter hints are dropped.
fn type_hint_texts(hints: &[lsp_types::InlayHint]) -> Vec<(u32, u32, String)> {
    hints.iter().filter(|hint| is_type_hint(hint)).map(|hint| (hint.position.line, hint.position.character, lsp_client::hint_text(hint))).collect()
}

fn editor_hints(text: &str, hints: &[lsp_types::InlayHint]) -> Vec<InlayHint> {
    type_hint_texts(hints)
        .into_iter()
        .map(|(line, character, label)| InlayHint { offset: position_to_offset(text, lsp_types::Position::new(line, character)), text: SharedString::from(label), color: None, kind: gpui_component::input::InlayHintKind::Type })
        .collect()
}

/// Code lenses with a title, as muted text at the end of the line they belong to (VS Code puts them above).
fn lens_hints(text: &str, lenses: &[lsp_types::CodeLens]) -> Vec<InlayHint> {
    lenses
        .iter()
        .filter_map(|lens| {
            let title = strip_icons(&lens.command.as_ref()?.title);
            (!title.is_empty()).then(|| InlayHint {
                offset: position_to_offset(text, lens.range.start),
                text: SharedString::from(title),
                color: None,
                kind: gpui_component::input::InlayHintKind::CodeLens,
            })
        })
        .collect()
}

/// Drops VS Code icon names like `$(play)` from a lens title.
fn strip_icons(title: &str) -> String {
    let mut out = String::new();
    let mut rest = title;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        match rest[start..].find(')') {
            Some(end) => rest = &rest[start + end + 1..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl EditorPane {
    /// Waits for typing to settle, then asks the server for hints. Each call replaces the wait.
    pub(crate) fn schedule_inlay_hints(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if file.server.is_none() {
            return;
        }
        file.inlay_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(INLAY_DEBOUNCE).await;
            this.update(cx, |pane, cx| pane.request_inlay_hints(editor_id, 1, cx)).ok();
        });
    }

    fn request_inlay_hints(&mut self, editor_id: EntityId, attempt: usize, cx: &mut Context<Self>) {
        let Some(request) = self.inlay_request(editor_id, cx) else { return };
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        file.inlay_task = cx.spawn(async move |this, cx| {
            let (length, hints, lenses) = cx.background_executor().spawn(async move { request.run() }).await;
            let got_hints = !hints.is_empty() || !lenses.is_empty();
            this.update(cx, |pane, cx| {
                pane.apply_inlay_hints(editor_id, length, hints, lenses, cx);
                if should_retry(attempt, got_hints) {
                    pane.schedule_inlay_retry(editor_id, attempt, cx);
                }
            })
            .ok();
        });
    }

    /// Asks again after a delay, for a server that is still indexing. Any edit replaces this wait.
    fn schedule_inlay_retry(&mut self, editor_id: EntityId, attempt: usize, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        file.inlay_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(INLAY_RETRY_DELAY).await;
            this.update(cx, |pane, cx| pane.request_inlay_hints(editor_id, attempt + 1, cx)).ok();
        });
    }

    fn inlay_request(&self, editor_id: EntityId, cx: &gpui_kit::App) -> Option<InlayRequest> {
        let file = self.files.iter().find(|file| file.editor.entity_id() == editor_id)?;
        let server = file.server.as_ref().filter(|server| server.client.is_alive() && (server.client.has_inlay_hints() || server.client.has_code_lens()))?;
        Some(InlayRequest { client: server.client.clone(), server_path: file.server_path.borrow().clone(), text: file.editor.read(cx).text().clone() })
    }

    /// Shows the hints only when the text still has the length they were asked for.
    fn apply_inlay_hints(&mut self, editor_id: EntityId, length: usize, hints: Vec<InlayHint>, lenses: Vec<InlayHint>, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter().find(|file| file.editor.entity_id() == editor_id) else { return };
        if file.editor.read(cx).value().len() != length {
            return;
        }
        file.editor.update(cx, |editor, cx| {
            editor.set_inlay_hints(hints, cx);
            editor.set_code_lenses(lenses, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{InlayHintLabel, Position};

    fn hint(line: u32, character: u32, label: &str, kind: Option<InlayHintKind>) -> lsp_types::InlayHint {
        lsp_types::InlayHint {
            position: Position::new(line, character),
            label: InlayHintLabel::String(label.to_string()),
            kind,
            text_edits: None,
            tooltip: None,
            padding_left: None,
            padding_right: None,
            data: None,
        }
    }

    #[::core::prelude::v1::test]
    fn code_lens_titles_become_line_end_hints() {
        let lens = |line, title: Option<&str>| lsp_types::CodeLens {
            range: lsp_types::Range::new(Position::new(line, 4), Position::new(line, 9)),
            command: title.map(|title| lsp_types::Command { title: title.to_string(), command: String::new(), arguments: None }),
            data: None,
        };
        let text = "a\nfunction f() {}\n";
        let hints = lens_hints(text, &[lens(1, Some("$(play) Run test")), lens(1, None), lens(1, Some("  "))]);
        assert_eq!(hints.len(), 1);
        assert_eq!((hints[0].offset, hints[0].text.as_ref()), (6, "Run test"));
    }

    #[::core::prelude::v1::test]
    fn retries_until_six_attempts_or_hints_arrive() {
        assert!(should_retry(1, false));
        assert!(should_retry(5, false));
        assert!(!should_retry(6, false));
        assert!(!should_retry(1, true));
    }

    #[::core::prelude::v1::test]
    fn keeps_type_hints_and_drops_parameter_hints() {
        let hints = [hint(2, 7, ": i32", Some(InlayHintKind::TYPE)), hint(3, 1, "name:", Some(InlayHintKind::PARAMETER)), hint(4, 0, ": u8", None)];
        let found = type_hint_texts(&hints);
        assert_eq!(found, vec![(2, 7, ": i32".to_string()), (4, 0, ": u8".to_string())]);
    }
}
