//! Error lens: the first diagnostic message of a line, shown after the end of that line.

use gpui_component::input::InlayHint;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, SharedString};
use lsp_types::{Diagnostic, DiagnosticSeverity};

const MAX_LENS_CHARS: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LensSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LensEntry {
    pub offset: usize,
    pub text: String,
    pub severity: LensSeverity,
}

fn lens_severity(diagnostic: &Diagnostic) -> LensSeverity {
    match diagnostic.severity {
        Some(DiagnosticSeverity::ERROR) | None => LensSeverity::Error,
        Some(DiagnosticSeverity::WARNING) => LensSeverity::Warning,
        _ => LensSeverity::Info,
    }
}

fn severity_rank(severity: LensSeverity) -> u8 {
    match severity {
        LensSeverity::Error => 0,
        LensSeverity::Warning => 1,
        LensSeverity::Info => 2,
    }
}

fn line_end_offsets(text: &str) -> Vec<usize> {
    let mut start = 0;
    text.split('\n')
        .map(|line| {
            let end = start + line.trim_end_matches('\r').len();
            start += line.len() + 1;
            end
        })
        .collect()
}

fn short_message(message: &str) -> String {
    message.lines().next().unwrap_or_default().chars().take(MAX_LENS_CHARS).collect()
}

/// One entry per line: its most severe diagnostic (the first one on a tie), placed at the line end.
pub fn lens_entries(diagnostics: &[Diagnostic], text: &str) -> Vec<LensEntry> {
    let line_ends = line_end_offsets(text);
    let mut entries: Vec<(u32, LensEntry)> = Vec::new();
    for diagnostic in diagnostics {
        let line = diagnostic.range.start.line;
        let Some(&offset) = line_ends.get(line as usize) else { continue };
        let message = short_message(&diagnostic.message);
        if message.is_empty() {
            continue;
        }
        let entry = LensEntry { offset, text: message, severity: lens_severity(diagnostic) };
        match entries.iter_mut().find(|(entry_line, _)| *entry_line == line) {
            Some((_, existing)) if severity_rank(entry.severity) < severity_rank(existing.severity) => *existing = entry,
            Some(_) => {}
            None => entries.push((line, entry)),
        }
    }
    entries.sort_by_key(|(line, _)| *line);
    entries.into_iter().map(|(_, entry)| entry).collect()
}

/// The lens as editor hints, coloured from the theme.
pub fn lens_hints(diagnostics: &[Diagnostic], text: &str, cx: &App) -> Vec<InlayHint> {
    let theme = cx.theme();
    lens_entries(diagnostics, text)
        .into_iter()
        .map(|entry| {
            let color = match entry.severity {
                LensSeverity::Error => theme.danger,
                LensSeverity::Warning => theme.warning,
                LensSeverity::Info => theme.muted_foreground,
            };
            InlayHint { offset: entry.offset, text: SharedString::from(entry.text), color: Some(color), kind: gpui_component::input::InlayHintKind::Diagnostic }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{Position, Range};

    fn diagnostic(line: u32, severity: Option<DiagnosticSeverity>, message: &str) -> Diagnostic {
        Diagnostic {
            range: Range::new(Position::new(line, 0), Position::new(line, 1)),
            severity,
            message: message.to_string(),
            ..Diagnostic::default()
        }
    }

    #[::core::prelude::v1::test]
    fn entry_sits_at_the_line_end() {
        let entries = lens_entries(&[diagnostic(1, None, "bad")], "ab\ncde\nf");
        assert_eq!(entries, vec![LensEntry { offset: 6, text: "bad".to_string(), severity: LensSeverity::Error }]);
    }

    #[::core::prelude::v1::test]
    fn most_severe_diagnostic_wins_a_line() {
        let warning = diagnostic(0, Some(DiagnosticSeverity::WARNING), "warn");
        let error = diagnostic(0, Some(DiagnosticSeverity::ERROR), "err");
        let entries = lens_entries(&[warning, error], "abc");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "err");
    }

    #[::core::prelude::v1::test]
    fn message_is_first_line_and_truncated() {
        let long = "x".repeat(300);
        let entries = lens_entries(&[diagnostic(0, None, &format!("{long}\nsecond"))], "abc");
        assert_eq!(entries[0].text.chars().count(), 120);
    }

    #[::core::prelude::v1::test]
    fn line_past_the_end_is_skipped() {
        assert!(lens_entries(&[diagnostic(5, None, "bad")], "abc").is_empty());
    }

    #[::core::prelude::v1::test]
    fn carriage_return_is_not_part_of_the_line() {
        let entries = lens_entries(&[diagnostic(0, None, "bad")], "ab\r\ncd");
        assert_eq!(entries[0].offset, 2);
    }
}
