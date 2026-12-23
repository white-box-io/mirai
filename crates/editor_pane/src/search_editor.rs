//! Search results as an editable tab (VS Code's search editor, Zed's multibuffer): every matching line of a project
//! search, under its file's name. Edit the lines and save (Ctrl+S): each changed line is written back to its file,
//! when that line on disk still reads as it did. Ctrl+click or F12 on a result line opens the file there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_component::input::{DefinitionProvider, Rope};
use lsp_types::LocationLink;

use super::*;

/// The files of a project search: each with its project-relative name and the 1-based lines that matched.
#[derive(Clone, Debug)]
pub struct SearchResultFile {
    pub path: PathBuf,
    pub relative: String,
    pub lines: Vec<usize>,
}

/// What a search tab was built from: the text each result line had, to know what changed and to spot outside edits.
pub(crate) struct SearchDoc {
    paths: HashMap<String, PathBuf>,
    originals: HashMap<(String, usize), String>,
}

/// One `  12: text` line of the tab, under the `relative:` line of its file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ResultLine {
    pub relative: String,
    pub line: usize,
    pub text: String,
}

const SEARCH_EXTENSION: &str = "mirai-search";

pub(crate) fn is_search_tab(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == SEARCH_EXTENSION)
}

/// The tab's name: never a file on disk, and safe as a path whatever the query holds.
fn tab_path(query: &str) -> PathBuf {
    let cleaned: String = query.chars().map(|character| if character.is_alphanumeric() || matches!(character, ' ' | '-' | '_') { character } else { '_' }).take(40).collect();
    PathBuf::from(format!("Search {}.{SEARCH_EXTENSION}", cleaned.trim()))
}

/// The tab's text. `files` holds each file's result lines with their full text.
pub(crate) fn build_text(query: &str, files: &[(String, Vec<(usize, String)>)]) -> String {
    let count: usize = files.iter().map(|(_, lines)| lines.len()).sum();
    let width = files.iter().flat_map(|(_, lines)| lines.iter().map(|(line, _)| line.to_string().len())).max().unwrap_or(1);
    let mut text = format!("# Search: {query}\n# {count} lines in {} files. Edit lines and save (Ctrl+S) to write them back to their files.\n", files.len());
    for (relative, lines) in files {
        text.push_str(&format!("\n{relative}:\n"));
        for (line, content) in lines {
            text.push_str(&format!("  {line:>width$}: {content}\n"));
        }
    }
    text
}

/// The result lines of the tab's text, each with the file it sits under.
pub(crate) fn parse(text: &str) -> Vec<ResultLine> {
    let mut current: Option<String> = None;
    let mut found = Vec::new();
    for raw in text.lines() {
        if raw.starts_with('#') || raw.trim().is_empty() {
            continue;
        }
        if !raw.starts_with(' ') {
            current = raw.strip_suffix(':').map(str::to_string);
            continue;
        }
        let (Some(relative), Some((number, content))) = (current.as_ref(), raw.trim_start().split_once(": ").or_else(|| raw.trim_start().strip_suffix(':').map(|number| (number, "")))) else { continue };
        let Ok(line) = number.parse::<usize>() else { continue };
        found.push(ResultLine { relative: relative.clone(), line, text: content.to_string() });
    }
    found
}

/// The result line at a byte offset of the tab's text.
fn result_at(text: &str, offset: usize) -> Option<ResultLine> {
    let offset = offset.min(text.len());
    let line_end = text[offset..].find('\n').map_or(text.len(), |at| offset + at);
    parse(&text[..line_end]).pop().filter(|_| text[..line_end].rsplit('\n').next().is_some_and(|last| last.starts_with(' ')))
}

/// `content` with its lines changed: (1-based line, text it must have now, new text). A line that no longer reads
/// as expected is left alone and counted as skipped. Line endings stay as they were.
pub(crate) fn apply_line_changes(content: &str, changes: &[(usize, String, String)]) -> (String, usize, usize) {
    let mut lines: Vec<String> = content.split_inclusive('\n').map(str::to_string).collect();
    let (mut applied, mut skipped) = (0, 0);
    for (line, expected, new_text) in changes {
        let Some(slot) = line.checked_sub(1).and_then(|index| lines.get_mut(index)) else {
            skipped += 1;
            continue;
        };
        let ending = if slot.ends_with("\r\n") { "\r\n" } else if slot.ends_with('\n') { "\n" } else { "" };
        if slot[..slot.len() - ending.len()] != **expected {
            skipped += 1;
            continue;
        }
        *slot = format!("{new_text}{ending}");
        applied += 1;
    }
    (lines.concat(), applied, skipped)
}

struct SearchLinks {
    paths: HashMap<String, PathBuf>,
}

impl DefinitionProvider for SearchLinks {
    fn definitions(&self, text: &Rope, offset: usize, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<Vec<LocationLink>>> {
        let text = text.to_string();
        let found = result_at(&text, offset).and_then(|result| {
            let target = self.paths.get(&result.relative)?;
            let uri = lsp_client::path_to_uri(target).parse().ok()?;
            let at = lsp_types::Range::new(Position::new(result.line.saturating_sub(1) as u32, 0), Position::new(result.line.saturating_sub(1) as u32, 0));
            Some(LocationLink { origin_selection_range: None, target_uri: uri, target_range: at, target_selection_range: at })
        });
        cx.background_spawn(async move { Ok(found.into_iter().collect()) })
    }
}

impl EditorPane {
    /// Opens a project search's results as an editable tab (a new one replaces an older tab for the same query).
    pub fn open_search_results(&mut self, query: String, files: Vec<SearchResultFile>, window: &mut Window, cx: &mut Context<Self>) {
        let mut paths = HashMap::new();
        let mut originals = HashMap::new();
        let mut shown = Vec::new();
        for file in files {
            let Ok(content) = std::fs::read_to_string(&file.path) else { continue };
            let all: Vec<&str> = content.lines().collect();
            let lines: Vec<(usize, String)> = file.lines.iter().filter_map(|line| Some((*line, all.get(line.checked_sub(1)?)?.to_string()))).collect();
            for (line, text) in &lines {
                originals.insert((file.relative.clone(), *line), text.clone());
            }
            paths.insert(file.relative.clone(), file.path.clone());
            shown.push((file.relative, lines));
        }
        let path = tab_path(&query);
        if let Some(index) = self.files.iter().position(|file| file.path == path) {
            self.files.remove(index);
        }
        let open_tabs: Vec<PathBuf> = self.files.iter().map(|file| file.path.clone()).collect();
        self.search_docs.retain(|tab, _| open_tabs.contains(tab));
        self.search_docs.insert(path.clone(), SearchDoc { paths: paths.clone(), originals });
        self.push_file(path, build_text(&query, &shown), "text", false, window, cx);
        if let Some(file) = self.files.last() {
            file.editor.update(cx, |state, cx| {
                state.lsp_mut().definition_provider = Some(Rc::new(SearchLinks { paths }));
                state.refresh(cx);
            });
        }
    }

    /// Ctrl+S on a search tab: writes each changed line back to its file. `Ok(None)` when it was not a search tab.
    pub(crate) fn save_search_tab(&mut self, index: usize, by_hand: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<Result<Option<PathBuf>, String>> {
        let tab = self.files.get(index)?.path.clone();
        let doc = self.search_docs.get(&tab)?;
        if !by_hand {
            // Auto-save never rewrites other files.
            return Some(Ok(None));
        }
        let current = self.files[index].editor.read(cx).value().to_string();
        let mut per_file: HashMap<PathBuf, Vec<(usize, String, String)>> = HashMap::new();
        let mut updated: Vec<((String, usize), String)> = Vec::new();
        for result in parse(&current) {
            let key = (result.relative.clone(), result.line);
            let (Some(original), Some(path)) = (doc.originals.get(&key), doc.paths.get(&result.relative)) else { continue };
            if *original != result.text {
                per_file.entry(path.clone()).or_default().push((result.line, original.clone(), result.text.clone()));
                updated.push((key, result.text));
            }
        }
        let (mut changed, mut skipped, mut unsaved, mut failed) = (Vec::new(), 0, 0, None);
        for (path, changes) in per_file {
            if self.is_path_dirty(&path) {
                unsaved += 1;
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                failed = Some(format!("could not read {}", path.display()));
                continue;
            };
            let (new_content, applied, missed) = apply_line_changes(&content, &changes);
            skipped += missed;
            if applied == 0 {
                continue;
            }
            match crate::atomic_write::write_atomic(&path, new_content.as_bytes()) {
                Ok(()) => changed.push(path),
                Err(error) => failed = Some(format!("could not save {}: {error}", path.display())),
            }
        }
        for path in &changed {
            self.reload_path(path, window, cx);
        }
        if let Some(doc) = self.search_docs.get_mut(&tab) {
            for (key, text) in updated {
                if changed.iter().any(|path| doc.paths.get(&key.0) == Some(path)) {
                    doc.originals.insert(key, text);
                }
            }
        }
        if let Some(file) = self.files.get_mut(index) {
            file.saved_text = current;
            file.dirty = false;
        }
        let mut summary = format!("Wrote {} {}", changed.len(), if changed.len() == 1 { "file" } else { "files" });
        if skipped > 0 {
            summary.push_str(&format!("; {skipped} lines skipped because they changed on disk"));
        }
        if unsaved > 0 {
            summary.push_str(&format!("; {unsaved} files with unsaved edits left alone"));
        }
        if let Some(failure) = failed {
            summary.push_str(&format!("; {failure}"));
        }
        self.notice = Some(summary);
        cx.notify();
        Some(Ok(None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn text_round_trips_through_parse() {
        let files = vec![("src/a.php".to_string(), vec![(3, "  $foo = 1;".to_string()), (12, "echo $foo;".to_string())]), ("b.js".to_string(), vec![(7, String::new())])];
        let text = build_text("foo", &files);
        let parsed = parse(&text);
        assert_eq!(parsed[0], ResultLine { relative: "src/a.php".into(), line: 3, text: "  $foo = 1;".into() });
        assert_eq!(parsed[1].line, 12);
        assert_eq!(parsed[2], ResultLine { relative: "b.js".into(), line: 7, text: String::new() });
        let at = text.find("echo").unwrap();
        assert_eq!(result_at(&text, at).map(|result| result.line), Some(12));
        assert_eq!(result_at(&text, text.find("b.js").unwrap()), None);
        assert!(is_search_tab(&tab_path("a/b: c")));
    }

    #[::core::prelude::v1::test]
    fn changed_lines_keep_endings_and_skip_outside_edits() {
        let content = "one\r\ntwo\r\nthree";
        let changes = vec![(2, "two".to_string(), "TWO".to_string()), (3, "three".to_string(), "3".to_string()), (1, "uno".to_string(), "x".to_string())];
        let (new_content, applied, skipped) = apply_line_changes(content, &changes);
        assert_eq!(new_content, "one\r\nTWO\r\n3");
        assert_eq!((applied, skipped), (2, 1));
    }
}
