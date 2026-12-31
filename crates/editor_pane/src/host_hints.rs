//! Code lenses, inlay hints, the outline and symbol highlights from VS Code extensions. Each is asked of the
//! extensions that registered it for the file, and their answers become the same LSP types the language server's
//! do, so they show the same way: lenses and type hints at line end, symbols in the outline, highlights as the soft
//! fill on the other uses of the word under the caret. The host's answers are read by pure functions here, unit tested.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use gpui_kit::{Context, EntityId};
use lsp_types::{CodeLens, Command, DocumentSymbol, InlayHint, InlayHintKind, InlayHintLabel, LocationLink, Position, Range};
use serde_json::{Value, json};
use vscode_exthost::app_host::app_host;
use vscode_exthost::docs::uri::DocUri;
use vscode_exthost::features::language::{FeatureReply, LanguageFeatures};
use vscode_exthost::features::registry::ProviderKind;

use crate::EditorPane;
use crate::host_edits::{doc_uri, host_language_id};

const WAIT: Duration = Duration::from_secs(4);
/// Lenses that come without a title are resolved one by one; the rest are left out.
const MAX_LENS_RESOLVES: usize = 40;

/// Whether an extension provides `kind` for the file.
pub(crate) fn host_serves(path: &Path, kind: ProviderKind) -> bool {
    let Some(linked) = app_host().linked() else { return false };
    let uri = doc_uri(path);
    linked.registry.lock().is_ok_and(|registry| !registry.providers_for(kind, &host_language_id(path), "file", &uri.path).is_empty())
}

/// Whether an extension gives the file inlay hints or code lenses.
pub(crate) fn host_gives_hints(path: &Path) -> bool {
    host_serves(path, ProviderKind::InlayHints) || host_serves(path, ProviderKind::CodeLens)
}

impl EditorPane {
    /// Asks again for the hints and lenses of every file in the host once extensions registered providers or said
    /// theirs changed. Runs with the diagnostics poll.
    pub(crate) fn refresh_host_hints(&mut self, cx: &mut Context<Self>) {
        thread_local! {
            /// Per pane: host, registry version, hint events and files in the host at the last look.
            static SEEN: RefCell<HashMap<EntityId, (u64, u64, u64, usize)>> = RefCell::new(HashMap::new());
        }
        let Some(linked) = app_host().linked() else { return };
        let Ok(registry) = linked.registry.lock() else { return };
        let stamp = (linked.generation, registry.version(), registry.hint_events(), self.files.iter().filter(|file| file.host_doc.is_some()).count());
        drop(registry);
        if SEEN.with(|seen| seen.borrow_mut().insert(cx.entity_id(), stamp)) == Some(stamp) {
            return;
        }
        let editors: Vec<EntityId> = self.files.iter().filter(|file| file.host_doc.is_some() && host_gives_hints(&file.path)).map(|file| file.editor.entity_id()).collect();
        for editor_id in editors {
            self.schedule_inlay_hints(editor_id, cx);
        }
    }
}

/// Every provider of `kind` for the file, asked at once; each (handle, answer) that came back in time.
fn ask_each(path: &Path, kind: ProviderKind, ask: impl Fn(&LanguageFeatures, u64, &DocUri) -> FeatureReply) -> Option<(LanguageFeatures, DocUri, Vec<(u64, Value)>)> {
    let linked = app_host().linked().filter(|linked| linked.is_running())?;
    let uri = doc_uri(path);
    let handles: Vec<u64> = linked.registry.lock().ok()?.providers_for(kind, &host_language_id(path), "file", &uri.path).into_iter().map(|provider| provider.handle).collect();
    if handles.is_empty() {
        return None;
    }
    let receivers: Vec<_> = handles.into_iter().map(|handle| (handle, ask(&linked.language, handle, &uri))).collect();
    let deadline = Instant::now() + WAIT;
    let answers = receivers
        .into_iter()
        .filter_map(|(handle, receiver)| match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Ok(value)) if !value.is_null() => Some((handle, value)),
            Ok(_) | Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => None,
        })
        .collect();
    Some((linked.language.clone(), uri, answers))
}

/// The extensions' inlay hints for lines `start..end` (zero-based, end exclusive) and their code lenses with a title.
pub(crate) fn host_hints_and_lenses(path: &Path, range: Range) -> (Vec<InlayHint>, Vec<CodeLens>) {
    let mut hints = Vec::new();
    if let Some((features, _, answers)) = ask_each(path, ProviderKind::InlayHints, |features, handle, uri| {
        features.inlay_hints(handle, uri, (range.start.line, range.start.character), (range.end.line, range.end.character))
    }) {
        for (handle, answer) in answers {
            hints.extend(inlay_hints(&answer));
            if let Some(cache_id) = answer["cacheId"].as_u64() {
                features.release_inlay_hints(handle, cache_id);
            }
        }
    }
    let mut lenses = Vec::new();
    if let Some((features, uri, answers)) = ask_each(path, ProviderKind::CodeLens, |features, handle, uri| features.code_lenses(handle, uri)) {
        let mut resolves = 0;
        for (handle, answer) in answers {
            for lens in answer["lenses"].as_array().into_iter().flatten() {
                let full = if lens["command"].is_null() && resolves < MAX_LENS_RESOLVES {
                    resolves += 1;
                    features.resolve_code_lens(handle, &uri, lens).recv_timeout(WAIT).ok().and_then(Result::ok).filter(|value| !value.is_null())
                } else {
                    None
                };
                lenses.extend(code_lens(full.as_ref().unwrap_or(lens)));
            }
            // Lens commands are not run from the editor yet, so the list can go now.
            if let Some(cache_id) = answer["cacheId"].as_u64() {
                features.release_code_lenses(handle, cache_id);
            }
        }
    }
    (hints, lenses)
}

/// The outline the first extension that gives one gives, as LSP document symbols.
pub(crate) fn host_document_symbols(path: &Path) -> Option<Vec<DocumentSymbol>> {
    let (_, _, answers) = ask_each(path, ProviderKind::DocumentSymbols, |features, handle, uri| features.document_symbols(handle, uri))?;
    answers.iter().map(|(_, answer)| document_symbols(answer)).find(|symbols| !symbols.is_empty())
}

/// The ranges extensions mark as uses of the symbol at `position`, or None when none answered.
pub(crate) fn host_document_highlights(path: &Path, position: Position) -> Option<Vec<Range>> {
    let (_, _, answers) = ask_each(path, ProviderKind::DocumentHighlights, |features, handle, uri| features.document_highlights(handle, uri, position.line, position.character))?;
    answers.iter().map(|(_, answer)| document_highlights(answer)).find(|ranges| !ranges.is_empty())
}

/// Ctrl+click on an extension's document link to a file: that file (at the line its `#L12` names), as a definition
/// link. Links to web addresses are left to the editor's own handling.
pub(crate) fn host_file_link_at(path: &Path, position: Position) -> Option<LocationLink> {
    let (features, uri, answers) = ask_each(path, ProviderKind::DocumentLinks, |features, handle, uri| features.document_links(handle, uri))?;
    let mut found = None;
    for (handle, answer) in answers {
        if found.is_none()
            && let Some((link, origin)) = answer["links"].as_array().into_iter().flatten().find_map(|link| range(&link["range"]).filter(|range| range.start <= position && position <= range.end).map(|range| (link, range)))
        {
            let url = if link["url"].is_null() && !link["cacheId"].is_null() {
                features.resolve_document_link(handle, &uri, &link["cacheId"]).recv_timeout(WAIT).ok().and_then(Result::ok).map(|resolved| resolved["url"].clone()).unwrap_or_default()
            } else {
                link["url"].clone()
            };
            found = file_link(&url, origin);
        }
        if let Some(cache_id) = answer["cacheId"].as_u64() {
            features.release_document_links(handle, cache_id);
        }
    }
    found
}

/// A link's `UriComponents` as a definition link, for `file` addresses only.
fn file_link(url: &Value, origin: Range) -> Option<LocationLink> {
    if url["scheme"].as_str() != Some("file") {
        return None;
    }
    let path = url["path"].as_str()?;
    let path = if path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
    let target_uri = format!("file://{}", path.replace('%', "%25").replace(' ', "%20")).parse().ok()?;
    // VS Code's `#L12` or `#L12,5` (1-based) names a line.
    let line = url["fragment"].as_str().map(|fragment| fragment.trim_start_matches('L')).and_then(|fragment| fragment.split(',').next()?.parse::<u32>().ok()).unwrap_or(1);
    let target = Range::new(Position::new(line.saturating_sub(1), 0), Position::new(line.saturating_sub(1), 0));
    Some(LocationLink { origin_selection_range: Some(origin), target_uri, target_range: target, target_selection_range: target })
}

/// A 1-based `IRange` as a zero-based LSP range.
fn range(value: &Value) -> Option<Range> {
    let number = |key: &str| value[key].as_u64().map(|number| number.saturating_sub(1) as u32);
    Some(Range::new(Position::new(number("startLineNumber")?, number("startColumn")?), Position::new(number("endLineNumber")?, number("endColumn")?)))
}

/// `{ hints: [{ label: string | [{ label }], position: { lineNumber, column }, kind? }] }` as LSP hints.
fn inlay_hints(answer: &Value) -> Vec<InlayHint> {
    answer["hints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|hint| {
            let label = match &hint["label"] {
                Value::String(text) => text.clone(),
                Value::Array(parts) => parts.iter().filter_map(|part| part["label"].as_str()).collect(),
                _ => return None,
            };
            let line = hint["position"]["lineNumber"].as_u64()?.saturating_sub(1) as u32;
            let character = hint["position"]["column"].as_u64()?.saturating_sub(1) as u32;
            Some(InlayHint {
                position: Position::new(line, character),
                label: InlayHintLabel::String(label),
                // `languages.InlayHintKind`: 1 Type, 2 Parameter.
                kind: match hint["kind"].as_u64() {
                    Some(1) => Some(InlayHintKind::TYPE),
                    Some(2) => Some(InlayHintKind::PARAMETER),
                    _ => None,
                },
                text_edits: None,
                tooltip: None,
                padding_left: hint["paddingLeft"].as_bool(),
                padding_right: hint["paddingRight"].as_bool(),
                data: None,
            })
        })
        .collect()
}

/// `{ range, command?: { id, title, arguments } }` as an LSP lens; one without a title is left out.
fn code_lens(lens: &Value) -> Option<CodeLens> {
    let title = lens["command"]["title"].as_str().filter(|title| !title.trim().is_empty())?;
    Some(CodeLens {
        range: range(&lens["range"])?,
        command: Some(Command { title: title.to_owned(), command: lens["command"]["id"].as_str().unwrap_or_default().to_owned(), arguments: lens["command"]["arguments"].as_array().cloned() }),
        data: None,
    })
}

/// `[{ name, detail, kind, range, selectionRange, children }]` (Monaco's 0-based `SymbolKind`) as LSP symbols.
fn document_symbols(answer: &Value) -> Vec<DocumentSymbol> {
    answer.as_array().into_iter().flatten().filter_map(lsp_symbol).filter_map(|symbol| serde_json::from_value(symbol).ok()).collect()
}

fn lsp_symbol(symbol: &Value) -> Option<Value> {
    let lsp_range = |value: &Value| {
        let range = range(value)?;
        Some(json!({ "start": { "line": range.start.line, "character": range.start.character }, "end": { "line": range.end.line, "character": range.end.character } }))
    };
    let whole = lsp_range(&symbol["range"])?;
    let children: Vec<Value> = symbol["children"].as_array().into_iter().flatten().filter_map(lsp_symbol).collect();
    Some(json!({
        "name": symbol["name"].as_str()?,
        "detail": symbol["detail"].as_str(),
        // LSP's SymbolKind counts from 1 (File), Monaco's from 0.
        "kind": symbol["kind"].as_u64().unwrap_or(12) + 1,
        "selectionRange": lsp_range(&symbol["selectionRange"]).unwrap_or_else(|| whole.clone()),
        "range": whole,
        "children": children,
    }))
}

/// `[{ range, kind }]` as LSP ranges.
fn document_highlights(answer: &Value) -> Vec<Range> {
    answer.as_array().into_iter().flatten().filter_map(|highlight| range(&highlight["range"])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_based(line: u64, start: u64, end: u64) -> Value {
        json!({ "startLineNumber": line, "startColumn": start, "endLineNumber": line, "endColumn": end })
    }

    #[::core::prelude::v1::test]
    fn hints_read_labels_parts_and_kinds() {
        let answer = json!({ "cacheId": 1, "hints": [
            { "label": ": string", "position": { "lineNumber": 3, "column": 9 }, "kind": 1, "cacheId": [1, 0] },
            { "label": [{ "label": "name" }, { "label": ":" }], "position": { "lineNumber": 4, "column": 2 }, "kind": 2 },
            { "label": 5, "position": { "lineNumber": 1, "column": 1 } }
        ] });
        let hints = inlay_hints(&answer);
        assert_eq!(hints.len(), 2);
        assert_eq!(hints[0].position, Position::new(2, 8));
        assert_eq!(hints[0].kind, Some(InlayHintKind::TYPE));
        assert!(matches!(&hints[1].label, InlayHintLabel::String(text) if text == "name:"));
    }

    #[::core::prelude::v1::test]
    fn lenses_need_a_title() {
        let lens = code_lens(&json!({ "cacheId": [1, 0], "range": one_based(2, 1, 9), "command": { "id": "__vsc1", "title": "$(play) Run", "arguments": ["x /1"] } })).unwrap();
        assert_eq!(lens.range.start, Position::new(1, 0));
        assert_eq!(lens.command.unwrap().title, "$(play) Run");
        assert!(code_lens(&json!({ "range": one_based(2, 1, 9) })).is_none());
        assert!(code_lens(&json!({ "range": one_based(2, 1, 9), "command": { "id": "x", "title": " " } })).is_none());
    }

    #[::core::prelude::v1::test]
    fn symbols_shift_the_kind_and_keep_children() {
        let answer = json!([{ "name": "Shop", "detail": "", "kind": 4, "range": one_based(1, 1, 20), "selectionRange": one_based(1, 7, 11), "children": [
            { "name": "price", "kind": 5, "range": one_based(2, 5, 30), "selectionRange": one_based(2, 14, 19), "children": [] }
        ] }]);
        let symbols = document_symbols(&answer);
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].kind, lsp_types::SymbolKind::CLASS);
        let children = symbols[0].children.as_ref().unwrap();
        assert_eq!((children[0].name.as_str(), children[0].kind), ("price", lsp_types::SymbolKind::METHOD));
        assert_eq!(children[0].selection_range.start, Position::new(1, 13));
    }

    #[::core::prelude::v1::test]
    fn file_links_read_the_path_and_line() {
        let origin = Range::new(Position::new(0, 0), Position::new(0, 5));
        let link = file_link(&json!({ "scheme": "file", "path": "/c:/my app/main.xml", "fragment": "L12,3" }), origin).unwrap();
        assert_eq!(link.target_uri.as_str(), "file:///c:/my%20app/main.xml");
        assert_eq!(link.target_range.start, Position::new(11, 0));
        assert!(file_link(&json!({ "scheme": "https", "path": "/docs" }), origin).is_none());
        assert_eq!(file_link(&json!({ "scheme": "file", "path": "/a.php" }), origin).unwrap().target_range.start, Position::new(0, 0));
    }

    #[::core::prelude::v1::test]
    fn highlights_are_ranges() {
        let ranges = document_highlights(&json!([{ "range": one_based(1, 1, 4), "kind": 1 }, { "range": one_based(3, 5, 8), "kind": 2 }]));
        assert_eq!(ranges, vec![Range::new(Position::new(0, 0), Position::new(0, 3)), Range::new(Position::new(2, 4), Position::new(2, 7))]);
    }
}
