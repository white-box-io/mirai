//! ESLint "stylish" output: one header with totals, then per file one compact line per problem.
//! RTK reads ESLint as JSON; agents run it with the default format, so this reads the text.

use crate::detect::CommandInfo;
use crate::text::truncate_chars;
use regex::Regex;
use std::sync::LazyLock;

const MAX_MESSAGE_CHARS: usize = 140;

static PROBLEM_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s+(\d+):(\d+)\s+(error|warning)\s+(.*?)(?:\s{2,}(\S+))?\s*$").expect("valid eslint regex")
});

struct Problem {
    line: String,
    severity: String,
    message: String,
    rule: String,
}

struct FileProblems {
    path: String,
    problems: Vec<Problem>,
}

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let files = parse_files(output);
    if files.is_empty() {
        return None;
    }
    Some(render(&files))
}

fn parse_files(output: &str) -> Vec<FileProblems> {
    let mut files: Vec<FileProblems> = Vec::new();
    let mut pending_path: Option<String> = None;

    for line in output.lines() {
        if let Some(problem) = parse_problem(line) {
            attach_problem(&mut files, &mut pending_path, problem);
        } else if is_path_line(line) {
            pending_path = Some(line.trim().to_string());
        }
    }
    files
}

fn attach_problem(files: &mut Vec<FileProblems>, pending_path: &mut Option<String>, problem: Problem) {
    if let Some(path) = pending_path.take() {
        files.push(FileProblems { path, problems: Vec::new() });
    }
    match files.last_mut() {
        Some(file) => file.problems.push(problem),
        None => files.push(FileProblems { path: "(unknown file)".to_string(), problems: vec![problem] }),
    }
}

fn parse_problem(line: &str) -> Option<Problem> {
    let captures = PROBLEM_LINE.captures(line)?;
    Some(Problem {
        line: format!("{}:{}", &captures[1], &captures[2]),
        severity: captures[3].to_string(),
        message: captures[4].trim().to_string(),
        rule: captures.get(5).map(|rule| rule.as_str().to_string()).unwrap_or_default(),
    })
}

fn is_path_line(line: &str) -> bool {
    let not_indented = !line.starts_with(' ') && !line.starts_with('\t');
    let is_summary = line.starts_with('✖') || line.contains("potentially fixable");
    not_indented && !line.trim().is_empty() && !is_summary
}

fn render(files: &[FileProblems]) -> String {
    let all_problems = files.iter().flat_map(|file| file.problems.iter());
    let errors = all_problems.clone().filter(|problem| problem.severity == "error").count();
    let warnings = all_problems.count() - errors;

    let mut lines = vec![format!("ESLint: {errors} errors, {warnings} warnings in {} files", files.len())];
    for file in files {
        lines.push(format!("{} ({})", file.path, file.problems.len()));
        for problem in &file.problems {
            let message = truncate_chars(&problem.message, MAX_MESSAGE_CHARS);
            let rule = if problem.rule.is_empty() { String::new() } else { format!("{} ", problem.rule) };
            lines.push(format!("  {} {} {rule}{message}", problem.line, problem.severity));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "/home/me/app/src/a.js\n   1:7   error    'x' is assigned a value but never used   no-unused-vars\n  10:1   warning  Missing semicolon                        semi\n\n/home/me/app/src/b.js\n  3:5  error  Unexpected console statement  no-console\n\n✖ 3 problems (2 errors, 1 warning)\n  1 error and 1 warning potentially fixable with the `--fix` option.\n";

    #[::core::prelude::v1::test]
    fn compacts_stylish_output() {
        let text = filter(OUTPUT, &CommandInfo::default()).unwrap();
        let expected = "ESLint: 2 errors, 1 warnings in 2 files\n/home/me/app/src/a.js (2)\n  1:7 error no-unused-vars 'x' is assigned a value but never used\n  10:1 warning semi Missing semicolon\n/home/me/app/src/b.js (1)\n  3:5 error no-console Unexpected console statement";
        assert_eq!(text, expected);
    }

    #[::core::prelude::v1::test]
    fn other_text_is_not_claimed() {
        assert!(filter("Oops! Something went wrong!", &CommandInfo::default()).is_none());
    }
}
