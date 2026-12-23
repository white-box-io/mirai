//! VS Code's line commands, which the editor lacked: toggle line comment (Ctrl+/), toggle block comment
//! (Shift+Alt+A), move lines (Alt+Up/Down), copy lines (Shift+Alt+Up/Down), delete lines (Ctrl+Shift+K), insert a
//! line above (Ctrl+Shift+Enter), join lines, sort lines, upper / lower case and trim trailing whitespace.
//! Each is one replacement of whole lines, so Ctrl+Z undoes it in one step; the transforms are pure and tested.

use std::ops::Range;
use std::path::Path;

use gpui_kit::*;

use crate::EditorPane;

actions!(
    editor_pane,
    [
        ToggleLineComment,
        ToggleBlockComment,
        MoveLinesUp,
        MoveLinesDown,
        CopyLinesUp,
        CopyLinesDown,
        DeleteLines,
        InsertLineAbove,
        JoinLines,
        SortLinesAscending,
        SortLinesDescending,
        TransformToUppercase,
        TransformToLowercase,
        TrimTrailingWhitespace
    ]
);

/// What a command does: replace `range` (bytes) with `text`, then select `selection`.
#[derive(Debug, PartialEq)]
pub(crate) struct LineEdit {
    pub range: Range<usize>,
    pub text: String,
    pub selection: Range<usize>,
}

/// The byte range of the whole lines the selection touches, without the last line's newline. A selection that ends
/// at the start of a line leaves that line out, as in VS Code.
fn line_span(text: &str, selection: &Range<usize>) -> Range<usize> {
    let start = text[..selection.start].rfind('\n').map(|at| at + 1).unwrap_or(0);
    let mut end_at = selection.end;
    if selection.end > selection.start && text[..selection.end].ends_with('\n') {
        end_at -= 1;
    }
    let end = text[end_at.max(start)..].find('\n').map(|at| at + end_at.max(start)).unwrap_or(text.len());
    start..end
}

/// The comment tokens of a file's language: line comment, and block comment pair.
pub(crate) fn comment_tokens(path: &Path) -> (Option<&'static str>, Option<(&'static str, &'static str)>) {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "rs" | "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java" | "kt" | "kts" | "go" | "swift" | "dart" | "scala" | "jsonc" | "zig" | "groovy" | "gradle" => {
            (Some("//"), Some(("/*", "*/")))
        }
        "php" => (Some("//"), Some(("/*", "*/"))),
        "css" | "less" => (None, Some(("/*", "*/"))),
        "scss" | "sass" => (Some("//"), Some(("/*", "*/"))),
        "py" | "rb" | "sh" | "bash" | "zsh" | "ps1" | "psm1" | "yaml" | "yml" | "toml" | "r" | "pl" | "dockerfile" | "make" | "mk" | "cmake" | "ini" | "conf" | "env" | "gitignore" | "nim" | "cr" | "ex" | "exs" => {
            (Some("#"), None)
        }
        "sql" | "lua" | "hs" => (Some("--"), None),
        "html" | "htm" | "xml" | "svg" | "vue" | "md" | "markdown" | "xaml" | "csproj" => (None, Some(("<!--", "-->"))),
        "bat" | "cmd" => (Some("REM"), None),
        "vim" => (Some("\""), None),
        "clj" | "lisp" | "el" | "scm" => (Some(";"), None),
        "json" => (None, None),
        _ => (Some("//"), Some(("/*", "*/"))),
    }
}

/// The comment tokens where the caret is: a template's PHP, HTML, `<style>` or `<script>` part has its own.
pub(crate) fn comment_tokens_at(path: &Path, text: &str, offset: usize) -> (Option<&'static str>, Option<(&'static str, &'static str)>) {
    // Like VS Code, the language at the line's first character that is not a space decides.
    let line_start = text[..offset.min(text.len())].rfind('\n').map(|at| at + 1).unwrap_or(0);
    let first = line_start + text[line_start..].find(|c: char| c != ' ' && c != '\t').unwrap_or(0);
    match crate::embedded_regions::region_at(path, text, first) {
        Some(region) => region.comment_tokens(),
        None => comment_tokens(path),
    }
}

/// Ctrl+/: comments every touched line, or uncomments them when all (non-blank) already are.
pub(crate) fn toggle_line_comment(text: &str, selection: Range<usize>, token: &str) -> LineEdit {
    let span = line_span(text, &selection);
    let lines: Vec<&str> = text[span.clone()].split('\n').collect();
    let filled: Vec<&&str> = lines.iter().filter(|line| !line.trim().is_empty()).collect();
    let all_commented = !filled.is_empty() && filled.iter().all(|line| line.trim_start().starts_with(token));
    let indent = filled.iter().map(|line| line.len() - line.trim_start().len()).min().unwrap_or(0);
    let mut delta: isize = 0;
    let mut first_delta: isize = 0;
    let changed: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let (new_line, change) = if line.trim().is_empty() {
                (line.to_string(), 0)
            } else if all_commented {
                let at = line.len() - line.trim_start().len();
                let after = &line[at + token.len()..];
                let after = after.strip_prefix(' ').unwrap_or(after);
                let removed = line.len() - at - after.len();
                (format!("{}{}", &line[..at], after), -(removed as isize))
            } else {
                (format!("{}{} {}", &line[..indent], token, &line[indent..]), (token.len() + 1) as isize)
            };
            if index == 0 {
                first_delta = change;
            }
            delta += change;
            new_line
        })
        .collect();
    let shift = |offset: usize, by: isize| (offset as isize + by).max(span.start as isize) as usize;
    let selection = if selection.is_empty() { shift(selection.start, first_delta)..shift(selection.start, first_delta) } else { shift(selection.start, first_delta)..shift(selection.end, delta) };
    LineEdit { range: span, text: changed.join("\n"), selection }
}

/// Shift+Alt+A: wraps the selection in the block comment, or unwraps it when it already is one.
pub(crate) fn toggle_block_comment(text: &str, selection: Range<usize>, (open, close): (&str, &str)) -> LineEdit {
    let selection = if selection.is_empty() { line_span(text, &selection) } else { selection };
    let inner = &text[selection.clone()];
    let trimmed = inner.trim();
    if trimmed.starts_with(open) && trimmed.ends_with(close) && trimmed.len() >= open.len() + close.len() {
        let body = trimmed[open.len()..trimmed.len() - close.len()].trim_matches(' ');
        let lead = inner.len() - inner.trim_start().len();
        let tail = inner.len() - inner.trim_end().len();
        let new_text = format!("{}{}{}", &inner[..lead], body, &inner[inner.len() - tail..]);
        let end = selection.start + new_text.len();
        return LineEdit { range: selection.clone(), text: new_text, selection: selection.start..end };
    }
    let new_text = format!("{open} {inner} {close}");
    LineEdit { range: selection.clone(), selection: selection.start..selection.start + new_text.len(), text: new_text }
}

/// Alt+Up / Alt+Down: the touched lines swap with the line above or below. None at the top or bottom.
pub(crate) fn move_lines(text: &str, selection: Range<usize>, up: bool) -> Option<LineEdit> {
    let span = line_span(text, &selection);
    let block = &text[span.clone()];
    if up {
        if span.start == 0 {
            return None;
        }
        let above_start = text[..span.start - 1].rfind('\n').map(|at| at + 1).unwrap_or(0);
        let above = &text[above_start..span.start - 1];
        let shift = above.len() + 1;
        Some(LineEdit { range: above_start..span.end, text: format!("{block}\n{above}"), selection: selection.start - shift..selection.end - shift })
    } else {
        if span.end >= text.len() {
            return None;
        }
        let below_end = text[span.end + 1..].find('\n').map(|at| at + span.end + 1).unwrap_or(text.len());
        let below = &text[span.end + 1..below_end];
        let shift = below.len() + 1;
        Some(LineEdit { range: span.start..below_end, text: format!("{below}\n{block}"), selection: selection.start + shift..selection.end + shift })
    }
}

/// Shift+Alt+Up / Down: the touched lines are copied above or below; the selection moves onto the copy below.
pub(crate) fn copy_lines(text: &str, selection: Range<usize>, up: bool) -> LineEdit {
    let span = line_span(text, &selection);
    let block = &text[span.clone()];
    let shift = if up { 0 } else { block.len() + 1 };
    LineEdit { range: span.clone(), text: format!("{block}\n{block}"), selection: selection.start + shift..selection.end + shift }
}

/// Ctrl+Shift+K: the touched lines go, with their newline; the cursor stays on the line that takes their place.
pub(crate) fn delete_lines(text: &str, selection: Range<usize>) -> LineEdit {
    let span = line_span(text, &selection);
    let column = selection.start - span.start;
    if span.end < text.len() {
        let after = &text[span.end + 1..];
        let cursor = span.start + column.min(after.find('\n').unwrap_or(after.len()));
        return LineEdit { range: span.start..span.end + 1, text: String::new(), selection: cursor..cursor };
    }
    if span.start == 0 {
        return LineEdit { range: 0..span.end, text: String::new(), selection: 0..0 };
    }
    // The last line: its newline before it goes too, and the cursor moves up a line.
    let previous_start = text[..span.start - 1].rfind('\n').map(|at| at + 1).unwrap_or(0);
    let cursor = previous_start + column.min(span.start - 1 - previous_start);
    LineEdit { range: span.start - 1..span.end, text: String::new(), selection: cursor..cursor }
}

/// Ctrl+Shift+Enter: an empty line above, with the current line's indent; the cursor goes there.
pub(crate) fn insert_line_above(text: &str, selection: Range<usize>) -> LineEdit {
    let span = line_span(text, &(selection.start..selection.start));
    let line = &text[span.clone()];
    let indent = &line[..line.len() - line.trim_start().len()];
    let cursor = span.start + indent.len();
    LineEdit { range: span.start..span.start, text: format!("{indent}\n"), selection: cursor..cursor }
}

/// Join Lines: the touched lines (the next one too for a single line) become one, joined by a space.
pub(crate) fn join_lines(text: &str, selection: Range<usize>) -> Option<LineEdit> {
    let mut span = line_span(text, &selection);
    if !text[span.clone()].contains('\n') {
        if span.end >= text.len() {
            return None;
        }
        span.end = text[span.end + 1..].find('\n').map(|at| at + span.end + 1).unwrap_or(text.len());
    }
    let lines: Vec<&str> = text[span.clone()].split('\n').collect();
    let mut joined = lines[0].trim_end().to_string();
    for line in &lines[1..] {
        let line = line.trim();
        if !line.is_empty() {
            joined.push(' ');
            joined.push_str(line);
        }
    }
    let cursor = span.start + lines[0].trim_end().len();
    Some(LineEdit { range: span, text: joined, selection: cursor..cursor })
}

/// Applies `change` to each touched line (sort, case, trim); the whole lines stay selected.
pub(crate) fn map_lines(text: &str, selection: Range<usize>, change: impl Fn(Vec<&str>) -> Vec<String>) -> LineEdit {
    let span = line_span(text, &selection);
    let new_text = change(text[span.clone()].split('\n').collect()).join("\n");
    let selection = if selection.is_empty() { selection.start.min(span.start + new_text.len())..selection.start.min(span.start + new_text.len()) } else { span.start..span.start + new_text.len() };
    LineEdit { range: span, text: new_text, selection }
}

pub(crate) fn sort_lines(lines: Vec<&str>, descending: bool) -> Vec<String> {
    let mut sorted: Vec<String> = lines.into_iter().map(str::to_owned).collect();
    sorted.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    if descending {
        sorted.reverse();
    }
    sorted
}

impl EditorPane {
    fn apply_line_edit(&mut self, window: &mut Window, cx: &mut Context<Self>, edit: impl FnOnce(&str, Range<usize>, &Path) -> Option<LineEdit>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        let path = file.path.clone();
        file.editor.update(cx, |state, cx| {
            let text = state.value().to_string();
            let range = state.selected_range();
            let selection = range.start.min(range.end)..range.start.max(range.end);
            let Some(change) = edit(&text, selection, &path) else { return };
            if text.get(change.range.clone()) == Some(change.text.as_str()) {
                state.set_selected_range(change.selection, cx);
                return;
            }
            state.set_selected_range(change.range, cx);
            state.replace(change.text, window, cx);
            state.set_selected_range(change.selection, cx);
        });
    }

    pub(crate) fn run_line_command(&mut self, command: LineCommand, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_line_edit(window, cx, move |text, selection, path| match command {
            LineCommand::LineComment => {
                let (line, block) = comment_tokens_at(path, text, selection.start);
                match (line, block) {
                    (Some(token), _) => Some(toggle_line_comment(text, selection, token)),
                    (None, Some(pair)) => Some(toggle_block_comment(text, line_span(text, &selection), pair)),
                    _ => None,
                }
            }
            LineCommand::BlockComment => comment_tokens_at(path, text, selection.start).1.map(|pair| toggle_block_comment(text, selection, pair)),
            LineCommand::Move(up) => move_lines(text, selection, up),
            LineCommand::Copy(up) => Some(copy_lines(text, selection, up)),
            LineCommand::Delete => Some(delete_lines(text, selection)),
            LineCommand::InsertAbove => Some(insert_line_above(text, selection)),
            LineCommand::Join => join_lines(text, selection),
            LineCommand::Sort(descending) => Some(map_lines(text, selection, |lines| sort_lines(lines, descending))),
            LineCommand::Upper => Some(map_lines(text, selection, |lines| lines.into_iter().map(str::to_uppercase).collect())),
            LineCommand::Lower => Some(map_lines(text, selection, |lines| lines.into_iter().map(str::to_lowercase).collect())),
            LineCommand::TrimTrailing => Some(map_lines(text, 0..text.len(), |lines| lines.into_iter().map(|line| line.trim_end().to_owned()).collect())),
        });
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum LineCommand {
    LineComment,
    BlockComment,
    Move(bool),
    Copy(bool),
    Delete,
    InsertAbove,
    Join,
    Sort(bool),
    Upper,
    Lower,
    TrimTrailing,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, edit: &LineEdit) -> String {
        format!("{}{}{}", &text[..edit.range.start], edit.text, &text[edit.range.end..])
    }

    #[::core::prelude::v1::test]
    fn line_comment_toggles_at_the_smallest_indent() {
        let text = "fn a() {\n    let x = 1;\n        y();\n}";
        let start = text.find("let").unwrap();
        let end = text.find("y()").unwrap() + 3;
        let edit = toggle_line_comment(text, start..end, "//");
        let commented = apply(text, &edit);
        assert_eq!(commented, "fn a() {\n    // let x = 1;\n    //     y();\n}");
        let again = toggle_line_comment(&commented, edit.selection.clone(), "//");
        assert_eq!(apply(&commented, &again), text);
    }

    #[::core::prelude::v1::test]
    fn block_comment_wraps_and_unwraps() {
        let text = "a <b> c";
        let edit = toggle_block_comment(text, 2..5, ("<!--", "-->"));
        let wrapped = apply(text, &edit);
        assert_eq!(wrapped, "a <!-- <b> --> c");
        let back = toggle_block_comment(&wrapped, edit.selection.clone(), ("<!--", "-->"));
        assert_eq!(apply(&wrapped, &back), text);
    }

    #[::core::prelude::v1::test]
    fn move_and_copy_lines() {
        let text = "one\ntwo\nthree";
        let cursor = text.find("two").unwrap() + 1;
        let up = move_lines(text, cursor..cursor, true).unwrap();
        assert_eq!(apply(text, &up), "two\none\nthree");
        assert_eq!(&apply(text, &up)[up.selection.start..up.selection.start + 2], "wo");
        let down = move_lines(text, cursor..cursor, false).unwrap();
        assert_eq!(apply(text, &down), "one\nthree\ntwo");
        assert!(move_lines(text, 0..0, true).is_none());
        let copy = copy_lines(text, cursor..cursor, false);
        let copied = apply(text, &copy);
        assert_eq!(copied, "one\ntwo\ntwo\nthree");
        assert_eq!(copy.selection.start, cursor + 4);
    }

    #[::core::prelude::v1::test]
    fn delete_join_insert_and_map() {
        let text = "one\n  two\nthree";
        let cursor = text.find("two").unwrap();
        assert_eq!(apply(text, &delete_lines(text, cursor..cursor)), "one\nthree");
        assert_eq!(apply(text, &delete_lines(text, text.len()..text.len())), "one\n  two");
        assert_eq!(apply(text, &join_lines(text, 0..0).unwrap()), "one two\nthree");
        let above = insert_line_above(text, cursor..cursor);
        assert_eq!(apply(text, &above), "one\n  \n  two\nthree");
        assert_eq!(above.selection.start, 6);
        let sorted = map_lines("b\nA\nc", 0..5, |lines| sort_lines(lines, false));
        assert_eq!(sorted.text, "A\nb\nc");
        assert_eq!(apply("a  \nb\t", &map_lines("a  \nb\t", 0..6, |lines| lines.into_iter().map(|line| line.trim_end().to_owned()).collect())), "a\nb");
    }

    #[::core::prelude::v1::test]
    fn a_selection_ending_at_a_line_start_leaves_that_line_out() {
        let text = "a\nb\nc";
        assert_eq!(line_span(text, &(0..2)), 0..1);
        assert_eq!(comment_tokens(Path::new("x.py")).0, Some("#"));
        assert_eq!(comment_tokens(Path::new("x.html")).1, Some(("<!--", "-->")));
    }
}
