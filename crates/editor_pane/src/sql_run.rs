//! Run SQL from the editor: Ctrl+Enter in a .sql file (or the "Run SQL" command anywhere) sends the selection, or
//! the statement under the caret, to the Database page, which opens it in a new query tab and runs it on the
//! picked connection.

use gpui_component::input::Enter;

use super::*;

actions!(editor_pane, [RunSql]);

/// True for files whose Ctrl+Enter runs the statement instead of adding a line below.
pub(crate) fn is_sql_path(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("sql"))
}

/// Byte ranges of the statements in `text`, split on `;` outside quotes and comments. Each range leaves out the `;`.
pub(crate) fn statement_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    let bytes = text.as_bytes();
    let mut ranges = Vec::new();
    let (mut start, mut index) = (0, 0);
    while index < bytes.len() {
        match bytes[index] {
            quote @ (b'\'' | b'"' | b'`') => {
                index += 1;
                while index < bytes.len() && bytes[index] != quote {
                    if bytes[index] == b'\\' && quote != b'`' {
                        index += 1;
                    }
                    index += 1;
                }
            }
            b'-' if bytes.get(index + 1) == Some(&b'-') => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'#' => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index += 2;
                while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                    index += 1;
                }
                index += 1;
            }
            b';' => {
                ranges.push(start..index);
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    if start < text.len() {
        ranges.push(start..text.len());
    }
    ranges
}

/// The statement the caret is in. A caret after the last `;` of a line (or on a blank line after it) belongs to the
/// statement before, so Ctrl+Enter right after typing `...;` runs what was just typed.
pub(crate) fn statement_at(text: &str, offset: usize) -> Option<String> {
    let offset = offset.min(text.len());
    // Each statement from its first non-space character, so the blank lines after a `;` count as the gap before.
    let ranges: Vec<_> = statement_ranges(text)
        .into_iter()
        .filter(|range| !text[range.clone()].trim().is_empty())
        .map(|range| range.start + (text[range.clone()].len() - text[range.clone()].trim_start().len())..range.end)
        .collect();
    let containing = ranges.iter().find(|range| range.start <= offset && offset <= range.end);
    let chosen = containing.or_else(|| ranges.iter().rev().find(|range| range.end <= offset)).or_else(|| ranges.first())?;
    let statement = text[chosen.clone()].trim();
    (!statement.is_empty()).then(|| statement.to_string())
}

impl EditorPane {
    /// The selection, or the statement under the caret, of the active file.
    fn sql_to_run(&self, cx: &App) -> Option<String> {
        let file = self.files.get(self.active)?;
        let state = file.editor.read(cx);
        let range = state.selected_range();
        let text = state.value();
        let (start, end) = (range.start.min(range.end), range.start.max(range.end));
        if end > start {
            let selected = text.get(start..end)?.trim();
            return (!selected.is_empty()).then(|| selected.to_string());
        }
        statement_at(&text, state.cursor())
    }

    /// The "Run SQL" command.
    pub(crate) fn run_sql(&mut self, cx: &mut Context<Self>) {
        match self.sql_to_run(cx) {
            Some(sql) => cx.emit(EditorPaneEvent::RunSql { sql }),
            None => {
                self.notice = Some("Nothing to run: put the caret in a statement or select some SQL.".to_string());
                cx.notify();
            }
        }
    }

    /// Ctrl+Enter: runs SQL in a .sql file, and adds a line below everywhere else.
    pub(crate) fn run_sql_on_ctrl_enter(&mut self, action: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        if !action.secondary || action.shift {
            return;
        }
        let Some(file) = self.files.get(self.active) else { return };
        if !is_sql_path(&file.path) {
            return;
        }
        cx.stop_propagation();
        self.run_sql(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn statements_split_outside_quotes_and_comments() {
        let text = "SELECT ';' AS a; -- x; y\nSELECT 2 /* ; */;\n# z;\nUPDATE t SET n = \"a;b\"";
        let parts: Vec<&str> = statement_ranges(text).into_iter().map(|range| text[range].trim()).collect();
        assert_eq!(parts, vec!["SELECT ';' AS a", "-- x; y\nSELECT 2 /* ; */", "# z;\nUPDATE t SET n = \"a;b\""]);
    }

    #[::core::prelude::v1::test]
    fn caret_picks_the_statement_it_is_in_or_the_one_before() {
        let text = "SELECT 1;\n\nSELECT 2;\n";
        assert_eq!(statement_at(text, 3).as_deref(), Some("SELECT 1"));
        assert_eq!(statement_at(text, 9).as_deref(), Some("SELECT 1"));
        assert_eq!(statement_at(text, 14).as_deref(), Some("SELECT 2"));
        assert_eq!(statement_at(text, text.len()).as_deref(), Some("SELECT 2"));
        assert_eq!(statement_at("  \n", 1), None);
        assert!(is_sql_path(Path::new("db/seed.SQL")));
        assert!(!is_sql_path(Path::new("index.php")));
    }
}
