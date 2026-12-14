//! `tsc`: errors grouped by file with the error codes counted. Ported from RTK `tsc_cmd.rs`.

use crate::detect::CommandInfo;
use crate::text::truncate_chars;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const MAX_MESSAGE_CHARS: usize = 120;
const TOP_CODES_SHOWN: usize = 5;

static PLAIN_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?)\((\d+),(\d+)\):\s+(error|warning)\s+(TS\d+):\s+(.+)$").expect("valid tsc regex")
});
static PRETTY_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+)\s+-\s+(error|warning)\s+(TS\d+):\s+(.+)$").expect("valid tsc pretty regex")
});
static GLOBAL_ERROR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(error|warning)\s+(TS\d+):\s+(.+)$").expect("valid tsc global regex"));

struct Diagnostic {
    file: Option<String>,
    line: usize,
    code: String,
    message: String,
    context: Vec<String>,
}

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let diagnostics = parse_diagnostics(output);
    if diagnostics.is_empty() {
        return output.contains("Found 0 errors").then(|| "TypeScript: No errors found".to_string());
    }
    Some(render(&diagnostics))
}

fn parse_diagnostic_line(line: &str) -> Option<Diagnostic> {
    if let Some(captures) = PLAIN_ERROR.captures(line).or_else(|| PRETTY_ERROR.captures(line)) {
        return Some(Diagnostic {
            file: Some(captures[1].to_string()),
            line: captures[2].parse().unwrap_or(0),
            code: captures[5].to_string(),
            message: captures[6].to_string(),
            context: Vec::new(),
        });
    }
    let captures = GLOBAL_ERROR.captures(line)?;
    Some(Diagnostic {
        file: None,
        line: 0,
        code: captures[2].to_string(),
        message: captures[3].to_string(),
        context: Vec::new(),
    })
}

fn parse_diagnostics(output: &str) -> Vec<Diagnostic> {
    let lines: Vec<&str> = output.lines().collect();
    let mut diagnostics = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let Some(mut diagnostic) = parse_diagnostic_line(lines[index]) else {
            index += 1;
            continue;
        };
        index += 1;
        while index < lines.len() && is_context_line(lines[index]) {
            diagnostic.context.push(lines[index].trim().to_string());
            index += 1;
        }
        diagnostics.push(diagnostic);
    }
    diagnostics
}

fn is_context_line(line: &str) -> bool {
    let indented = line.starts_with("  ") || line.starts_with('\t');
    indented && !line.trim().is_empty() && parse_diagnostic_line(line).is_none()
}

fn render(diagnostics: &[Diagnostic]) -> String {
    let mut by_file: BTreeMap<&str, Vec<&Diagnostic>> = BTreeMap::new();
    let mut global: Vec<&Diagnostic> = Vec::new();
    let mut code_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for diagnostic in diagnostics {
        *code_counts.entry(diagnostic.code.as_str()).or_insert(0) += 1;
        match &diagnostic.file {
            Some(file) => by_file.entry(file.as_str()).or_default().push(diagnostic),
            None => global.push(diagnostic),
        }
    }

    let mut lines = vec![headline(diagnostics.len(), by_file.len())];
    if code_counts.len() > 1 {
        lines.push(top_codes_line(&code_counts));
    }
    if !global.is_empty() {
        lines.push(format!("global ({} errors)", global.len()));
        lines.extend(global.iter().flat_map(|diagnostic| diagnostic_lines(diagnostic, false)));
    }
    let mut files: Vec<(&str, Vec<&Diagnostic>)> = by_file.into_iter().collect();
    files.sort_by_key(|(file, entries)| (std::cmp::Reverse(entries.len()), *file));
    for (file, entries) in files {
        lines.push(format!("{file} ({} errors)", entries.len()));
        lines.extend(entries.iter().flat_map(|diagnostic| diagnostic_lines(diagnostic, true)));
    }
    lines.join("\n")
}

fn headline(total: usize, files: usize) -> String {
    if files == 0 {
        format!("TypeScript: {total} errors")
    } else {
        format!("TypeScript: {total} errors in {files} files")
    }
}

fn top_codes_line(code_counts: &BTreeMap<&str, usize>) -> String {
    let mut counts: Vec<(&str, usize)> = code_counts.iter().map(|(code, count)| (*code, *count)).collect();
    counts.sort_by_key(|(code, count)| (std::cmp::Reverse(*count), *code));
    let shown: Vec<String> = counts
        .iter()
        .take(TOP_CODES_SHOWN)
        .map(|(code, count)| format!("{code} ({count}x)"))
        .collect();
    format!("Top codes: {}", shown.join(", "))
}

fn diagnostic_lines(diagnostic: &Diagnostic, with_line_number: bool) -> Vec<String> {
    let message = truncate_chars(&diagnostic.message, MAX_MESSAGE_CHARS);
    let first = if with_line_number {
        format!("  L{}: {} {message}", diagnostic.line, diagnostic.code)
    } else {
        format!("  {} {message}", diagnostic.code)
    };
    let mut lines = vec![first];
    lines.extend(diagnostic.context.iter().map(|context| format!("    {}", truncate_chars(context, MAX_MESSAGE_CHARS))));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "src/a.ts(10,5): error TS2322: Type 'string' is not assignable to type 'number'.\n  Type 'string' is not assignable to type 'number'.\nsrc/a.ts(12,1): error TS2322: Type 'null' is not assignable to type 'number'.\nsrc/b.ts(3,7): error TS7006: Parameter 'x' implicitly has an 'any' type.\nerror TS6053: File 'missing.ts' not found.\n\nFound 4 errors in 2 files.\n";

    #[::core::prelude::v1::test]
    fn groups_by_file_and_counts_codes() {
        let text = filter(OUTPUT, &CommandInfo::default()).unwrap();
        let expected = "TypeScript: 4 errors in 2 files\nTop codes: TS2322 (2x), TS6053 (1x), TS7006 (1x)\nglobal (1 errors)\n  TS6053 File 'missing.ts' not found.\nsrc/a.ts (2 errors)\n  L10: TS2322 Type 'string' is not assignable to type 'number'.\n    Type 'string' is not assignable to type 'number'.\n  L12: TS2322 Type 'null' is not assignable to type 'number'.\nsrc/b.ts (1 errors)\n  L3: TS7006 Parameter 'x' implicitly has an 'any' type.";
        assert_eq!(text, expected);
    }

    #[::core::prelude::v1::test]
    fn pretty_format_is_understood() {
        let output = "src/a.ts:10:5 - error TS2322: Bad type.\n\n10   const x: number = 'a';\n";
        assert!(filter(output, &CommandInfo::default()).unwrap().contains("L10: TS2322 Bad type."));
    }

    #[::core::prelude::v1::test]
    fn clean_run_and_unknown_text() {
        assert_eq!(filter("Found 0 errors. Watching", &CommandInfo::default()).unwrap(), "TypeScript: No errors found");
        assert!(filter("something else entirely", &CommandInfo::default()).is_none());
    }
}
