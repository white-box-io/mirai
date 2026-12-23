//! What the status bar and the Problems panel read from the open files: cursor, indentation, line ending, diagnostics.

use gpui_kit::*;
use lsp_types::{Diagnostic, DiagnosticSeverity, Position};
use std::path::PathBuf;

use crate::EditorPane;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorStatus {
    /// 1-based.
    pub line: usize,
    /// 1-based, in characters.
    pub column: usize,
    pub tab_size: usize,
    /// The file is indented with tabs.
    pub hard_tabs: bool,
    pub line_ending: &'static str,
    pub language: &'static str,
    /// The file's encoding as VS Code names it ("UTF-8", "Japanese (Shift JIS)").
    pub encoding: &'static str,
}

impl EditorStatus {
    /// "Spaces: 2" or "Tab Size: 4", as VS Code's status bar says it.
    pub fn indent_label(&self) -> String {
        if self.hard_tabs { format!("Tab Size: {}", self.tab_size) } else { format!("Spaces: {}", self.tab_size) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// 0-based.
    pub line: u32,
    pub column: u32,
    pub severity: ProblemSeverity,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct FileProblems {
    pub path: PathBuf,
    pub problems: Vec<Problem>,
}

pub fn language_label(language: &str) -> String {
    match known_language_label(language) {
        Some(label) => label.to_string(),
        None if language == "text" || language.is_empty() => "Plain Text".to_string(),
        None => capitalised(language),
    }
}

fn capitalised(name: &str) -> String {
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn known_language_label(language: &str) -> Option<&'static str> {
    Some(match language {
        "rust" => "Rust",
        "javascript" => "JavaScript",
        "typescript" => "TypeScript",
        "tsx" => "TypeScript React",
        "json" => "JSON",
        "markdown" => "Markdown",
        "python" => "Python",
        "php" => "PHP",
        "html" => "HTML",
        "css" => "CSS",
        "toml" => "TOML",
        "yaml" => "YAML",
        "bash" => "Shell Script",
        "c" => "C",
        "cpp" => "C++",
        "java" => "Java",
        "go" => "Go",
        "ruby" => "Ruby",
        "sql" => "SQL",
        "lua" => "Lua",
        "kotlin" => "Kotlin",
        "swift" => "Swift",
        "csharp" => "C#",
        "svelte" => "Svelte",
        _ => return None,
    })
}

/// "CRLF" when the first line break of the text is a CRLF, else "LF".
pub fn line_ending_of(text: &str) -> &'static str {
    match text.find('\n') {
        Some(index) if index > 0 && text.as_bytes()[index - 1] == b'\r' => "CRLF",
        _ => "LF",
    }
}

fn severity_of(diagnostic: &Diagnostic) -> ProblemSeverity {
    match diagnostic.severity {
        Some(DiagnosticSeverity::ERROR) | None => ProblemSeverity::Error,
        Some(DiagnosticSeverity::WARNING) => ProblemSeverity::Warning,
        Some(_) => ProblemSeverity::Info,
    }
}

fn to_problem(diagnostic: &Diagnostic) -> Problem {
    Problem {
        line: diagnostic.range.start.line,
        column: diagnostic.range.start.character,
        severity: severity_of(diagnostic),
        message: diagnostic.message.lines().next().unwrap_or_default().to_string(),
    }
}

impl EditorPane {
    /// Cursor and format of the shown tab; None when it is not a real file.
    pub fn active_status(&self, cx: &App) -> Option<EditorStatus> {
        let file = self.files.get(self.active).filter(|file| !file.read_only)?;
        let position = file.editor.read(cx).cursor_position();
        let tab = self.tab_for(file.indent);
        Some(EditorStatus {
            line: position.line as usize + 1,
            column: position.character as usize + 1,
            tab_size: tab.tab_size,
            hard_tabs: tab.hard_tabs,
            line_ending: line_ending_of(&file.saved_text),
            language: crate::language::name_for(&file.path),
            encoding: file.encoding.label(),
        })
    }

    pub(crate) fn notify_if_status_changed(&mut self, cx: &mut Context<Self>) {
        let status = self.active_status(cx);
        if status != self.last_status {
            self.last_status = status;
            cx.notify();
        }
    }

    /// Moves the cursor of the shown tab to the 1-based line and column.
    pub fn go_to_line(&mut self, line: u32, column: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        let position = Position::new(line.saturating_sub(1), column.saturating_sub(1));
        file.editor.update(cx, |editor, cx| editor.set_cursor_position(position, window, cx));
    }

    /// (errors, warnings) over every open file, as last published by the language servers.
    pub fn problem_counts(&self) -> (usize, usize) {
        self.problem_counts
    }

    pub(crate) fn refresh_problem_counts(&mut self, cx: &mut Context<Self>) {
        let all = self.problems();
        let count = |severity| all.iter().flat_map(|file| &file.problems).filter(|problem| problem.severity == severity).count();
        let counts = (count(ProblemSeverity::Error), count(ProblemSeverity::Warning));
        if counts != self.problem_counts {
            self.problem_counts = counts;
            cx.notify();
        }
    }

    /// Diagnostics of every open file that has any, errors first inside each file.
    pub fn problems(&self) -> Vec<FileProblems> {
        let mut grouped = Vec::new();
        for file in &self.files {
            let Some(server) = &file.server else { continue };
            let mut problems: Vec<Problem> = server.client.diagnostics(&file.path).iter().map(to_problem).collect();
            if problems.is_empty() {
                continue;
            }
            problems.sort_by_key(|problem| (problem.severity as u8, problem.line, problem.column));
            grouped.push(FileProblems { path: file.path.clone(), problems });
        }
        grouped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn line_ending_reads_the_first_break() {
        assert_eq!(line_ending_of("a\r\nb\n"), "CRLF");
        assert_eq!(line_ending_of("a\nb\r\n"), "LF");
        assert_eq!(line_ending_of("no break"), "LF");
    }

    #[::core::prelude::v1::test]
    fn unknown_language_is_plain_text() {
        assert_eq!(language_label("php"), "PHP");
        assert_eq!(language_label("text"), "Plain Text");
    }
}
