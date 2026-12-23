//! Find references and rename from VS Code extensions (Intelephense, DEVSENSE PHP, ...). When an extension provides
//! them for the file it is asked first; the language server (if the file has one) answers when the extension has
//! nothing. The host's answers are read by pure functions here, unit tested.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lsp_types::{Position, Range, TextEdit};
use serde_json::Value;
use vscode_exthost::app_host::app_host;
use vscode_exthost::features::registry::ProviderKind;

use crate::host_edits::{doc_uri, host_language_id};
use crate::host_language::ask_host_within;
use crate::references::{self, MAX_REFERENCES, ReferenceRow};
use crate::text_edits::FileEdit;

/// A little longer than the host's own limit, so its answer (or its timeout error) arrives first.
const WAIT: Duration = Duration::from_secs(16);

/// Whether a running extension provides `kind` for the file.
pub(crate) fn host_serves(path: &Path, kind: ProviderKind) -> bool {
    let Some(linked) = app_host().linked().filter(|linked| linked.is_running()) else { return false };
    let uri = doc_uri(path);
    linked.registry.lock().is_ok_and(|registry| !registry.providers_for(kind, &host_language_id(path), "file", &uri.path).is_empty())
}

/// The places the symbol at `position` is used, from every extension that answers; sorted, no repeats.
pub(crate) fn host_reference_places(path: &PathBuf, position: Position) -> Vec<(PathBuf, Position)> {
    let answers = ask_host_within(path, ProviderKind::References, WAIT, |features, handle, uri| features.references(handle, uri, position.line, position.character));
    let mut places: Vec<(PathBuf, Position)> = answers.iter().flat_map(reference_places).collect();
    places.sort();
    places.dedup();
    places.truncate(MAX_REFERENCES);
    places
}

/// Reference rows grouped by file, the lines read from disk.
pub(crate) fn host_reference_rows(path: &PathBuf, position: Position, root: &Path) -> (usize, Vec<ReferenceRow>) {
    let places = host_reference_places(path, position);
    let count = places.len();
    let mut texts: HashMap<PathBuf, String> = HashMap::new();
    let rows = references::group_references(places, root, |file, line| {
        let text = texts.entry(file.to_path_buf()).or_insert_with(|| std::fs::read_to_string(file).unwrap_or_default());
        text.lines().nth(line as usize).unwrap_or_default().to_string()
    });
    (count, rows)
}

/// The first extension's rename edits; Err with its reason when it refuses, Ok(empty) when no extension answered.
pub(crate) fn host_rename(path: &PathBuf, position: Position, new_name: &str) -> Result<Vec<FileEdit>, String> {
    let answers = ask_host_within(path, ProviderKind::Rename, WAIT, |features, handle, uri| features.rename(handle, uri, position.line, position.character, new_name));
    let mut refused = None;
    for answer in &answers {
        match rename_file_edits(answer) {
            Ok(files) if !files.is_empty() => return Ok(files),
            Ok(_) => {}
            Err(reason) => refused = Some(reason),
        }
    }
    refused.map_or(Ok(Vec::new()), Err)
}

/// A host URI path (`/c:/p/a.php`) as a file path (`C:\p\a.php`, drive in capitals like Windows paths); other
/// paths stay as they are.
fn host_path(uri: &Value) -> Option<PathBuf> {
    if uri["scheme"].as_str().is_some_and(|scheme| scheme != "file") {
        return None;
    }
    let path = uri["path"].as_str()?;
    let bytes = path.as_bytes();
    if bytes.len() > 2 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        let windows = path[1..].replace('/', "\\");
        return Some(PathBuf::from(format!("{}{}", windows[..1].to_ascii_uppercase(), &windows[1..])));
    }
    Some(PathBuf::from(path))
}

/// A 1-based `IRange` as a zero-based LSP range.
fn range(value: &Value) -> Option<Range> {
    let number = |key: &str| value[key].as_u64().map(|number| number.saturating_sub(1) as u32);
    Some(Range::new(Position::new(number("startLineNumber")?, number("startColumn")?), Position::new(number("endLineNumber")?, number("endColumn")?)))
}

/// `[{ uri, range }]` as (file, start) places.
fn reference_places(answer: &Value) -> Vec<(PathBuf, Position)> {
    answer.as_array().into_iter().flatten().filter_map(|location| Some((host_path(&location["uri"])?, range(&location["range"])?.start))).collect()
}

/// `{ edits: [{ resource, textEdit: { range, text } }], rejectReason? }` as per-file edits, sorted by path.
/// File operations (create, rename, delete a file) are left out, as for language servers.
pub(crate) fn rename_file_edits(answer: &Value) -> Result<Vec<FileEdit>, String> {
    if let Some(reason) = answer["rejectReason"].as_str() {
        return Err(reason.to_owned());
    }
    let mut files: Vec<FileEdit> = Vec::new();
    for edit in answer["edits"].as_array().into_iter().flatten() {
        let Some(path) = host_path(&edit["resource"]) else { continue };
        let Some(range) = range(&edit["textEdit"]["range"]) else { continue };
        let text_edit = TextEdit { range, new_text: edit["textEdit"]["text"].as_str().unwrap_or_default().to_owned() };
        match files.iter_mut().find(|file| file.path == path) {
            Some(file) => file.edits.push(text_edit),
            None => files.push(FileEdit { path, edits: vec![text_edit] }),
        }
    }
    files.sort_by(|first, second| first.path.cmp(&second.path));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one_based(line: u64, start: u64, end: u64) -> Value {
        json!({ "startLineNumber": line, "startColumn": start, "endLineNumber": line, "endColumn": end })
    }

    #[::core::prelude::v1::test]
    fn references_read_windows_paths_and_zero_based_starts() {
        let answer = json!([
            { "uri": { "scheme": "file", "path": "/c:/p/a.php" }, "range": one_based(3, 5, 9) },
            { "uri": { "scheme": "untitled", "path": "x" }, "range": one_based(1, 1, 2) }
        ]);
        let places = reference_places(&answer);
        assert_eq!(places, vec![(PathBuf::from("C:\\p\\a.php"), Position::new(2, 4))]);
    }

    #[::core::prelude::v1::test]
    fn rename_edits_are_grouped_by_file() {
        let answer = json!({ "edits": [
            { "resource": { "scheme": "file", "path": "/c:/p/b.php" }, "textEdit": { "range": one_based(1, 1, 4), "text": "new" } },
            { "resource": { "scheme": "file", "path": "/c:/p/a.php" }, "textEdit": { "range": one_based(2, 3, 6), "text": "new" } },
            { "resource": { "scheme": "file", "path": "/c:/p/b.php" }, "textEdit": { "range": one_based(5, 1, 4), "text": "new" } },
            { "oldResource": { "scheme": "file", "path": "/c:/p/c.php" }, "newResource": { "scheme": "file", "path": "/c:/p/d.php" } }
        ] });
        let files = rename_file_edits(&answer).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, PathBuf::from("C:\\p\\a.php"));
        assert_eq!(files[1].edits.len(), 2);
        assert_eq!(files[1].edits[1].range.start, Position::new(4, 0));
    }

    #[::core::prelude::v1::test]
    fn a_refused_rename_gives_the_reason() {
        assert_eq!(rename_file_edits(&json!({ "edits": [], "rejectReason": "Cannot rename a keyword" })).err().as_deref(), Some("Cannot rename a keyword"));
    }
}
