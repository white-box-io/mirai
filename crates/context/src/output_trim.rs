//! Shrinks tool and terminal output: strips ANSI, collapses repeats, keeps errors with context plus the head and tail.

use crate::tokens::estimate;
use regex::Regex;
use std::sync::OnceLock;

const HEAD_LINES: usize = 20;
const TAIL_LINES: usize = 40;
const ERROR_CONTEXT_LINES: usize = 2;
const MIN_SIMILAR_RUN: usize = 3;
const CHARS_PER_TOKEN: usize = 4;

/// Head, tail, error context. Tried in order until the text fits.
const SHRINK_STEPS: &[(usize, usize, usize)] = &[
    (HEAD_LINES, TAIL_LINES, ERROR_CONTEXT_LINES),
    (10, 20, 1),
    (5, 10, 0),
];

fn ansi_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]").expect("ansi pattern is valid"))
}

fn important_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"(?i)error|warning|fail|exception|panic|fatal|parse error").expect("important pattern is valid"))
}

fn digits_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\d+").expect("digits pattern is valid"))
}

pub fn strip_ansi(text: &str) -> String {
    ansi_pattern().replace_all(text, "").into_owned()
}

/// Text that already fits is returned as it is (only ANSI removed).
pub fn trim(text: &str, max_tokens: usize) -> String {
    let clean = clean_lines(&strip_ansi(text));
    if estimate(&clean) <= max_tokens {
        return clean;
    }
    let collapsed = collapse_similar_lines(clean.lines().map(String::from).collect());
    for &(head, tail, context) in SHRINK_STEPS {
        let candidate = select_lines(&collapsed, head, tail, context);
        if estimate(&candidate) <= max_tokens {
            return candidate;
        }
    }
    cut_middle(&select_lines(&collapsed, 0, 0, 0), max_tokens * CHARS_PER_TOKEN)
}

/// A progress bar redraws one line with `\r`; only the last drawing matters.
fn clean_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(|line| line.rsplit('\r').next().unwrap_or(line)).collect();
    lines.join("\n")
}

fn similarity_key(line: &str) -> String {
    digits_pattern().replace_all(line.trim(), "#").into_owned()
}

fn collapse_similar_lines(lines: Vec<String>) -> Vec<String> {
    let mut result = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let key = similarity_key(&lines[index]);
        let run_length = lines[index..].iter().take_while(|line| similarity_key(line) == key).count();
        result.push(lines[index].clone());
        if run_length >= MIN_SIMILAR_RUN && !key.is_empty() {
            result.push(format!("… {} similar lines", run_length - 1));
            index += run_length;
        } else {
            index += 1;
        }
    }
    result
}

fn select_lines(lines: &[String], head: usize, tail: usize, context: usize) -> String {
    let mut keep = vec![false; lines.len()];
    mark_range(&mut keep, 0, head);
    mark_range(&mut keep, lines.len().saturating_sub(tail), lines.len());
    for (index, line) in lines.iter().enumerate() {
        if important_pattern().is_match(line) {
            mark_range(&mut keep, index.saturating_sub(context), index + context + 1);
        }
    }
    join_kept_lines(lines, &keep)
}

fn mark_range(keep: &mut [bool], start: usize, end: usize) {
    for flag in keep.iter_mut().take(end).skip(start) {
        *flag = true;
    }
}

fn join_kept_lines(lines: &[String], keep: &[bool]) -> String {
    let mut output: Vec<String> = Vec::new();
    let mut skipped = 0;
    for (line, kept) in lines.iter().zip(keep) {
        if *kept {
            push_skipped_marker(&mut output, skipped);
            skipped = 0;
            output.push(line.clone());
        } else {
            skipped += 1;
        }
    }
    push_skipped_marker(&mut output, skipped);
    output.join("\n")
}

fn push_skipped_marker(output: &mut Vec<String>, skipped: usize) {
    if skipped > 0 {
        output.push(format!("… {skipped} lines omitted"));
    }
}

fn cut_middle(text: &str, max_chars: usize) -> String {
    let characters: Vec<char> = text.chars().collect();
    if characters.len() <= max_chars {
        return text.to_string();
    }
    let half = max_chars / 2;
    let start: String = characters[..half].iter().collect();
    let end: String = characters[characters.len() - half..].iter().collect();
    format!("{start}\n… cut …\n{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered_log(count: usize) -> String {
        (1..=count).map(|number| format!("step {number} ok")).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn strips_ansi_colours() {
        assert_eq!(strip_ansi("\x1b[31mred\x1b[0m text \x1b[1;32mgreen\x1b[0m"), "red text green");
    }

    #[test]
    fn text_that_fits_is_unchanged() {
        let text = "line one\nline two\nerror: small";
        assert_eq!(trim(text, 1000), text);
    }

    #[test]
    fn ansi_is_removed_even_when_text_fits() {
        assert_eq!(trim("\x1b[31merror\x1b[0m", 1000), "error");
    }

    #[test]
    fn identical_lines_collapse() {
        let text = (0..40).map(|_| "retrying connection").collect::<Vec<_>>().join("\n");
        let trimmed = trim(&text, 10);
        assert_eq!(trimmed, "retrying connection\n… 39 similar lines");
    }

    #[test]
    fn lines_differing_by_numbers_collapse() {
        let trimmed = trim(&numbered_log(38), 10);
        assert!(trimmed.contains("… 37 similar lines"), "{trimmed}");
    }

    #[test]
    fn error_in_the_middle_is_kept_with_context() {
        let mut lines: Vec<String> = (0..300).map(|number| format!("unique line {}", "x".repeat(number % 7) + &number.to_string() + "abc")).collect();
        lines[150] = "PHP Parse error: syntax error in index.php".to_string();
        let trimmed = trim(&lines.join("\n"), 400);
        assert!(trimmed.contains("Parse error"));
        assert!(trimmed.contains(&lines[148]));
        assert!(trimmed.contains(&lines[152]));
        assert!(trimmed.contains("lines omitted"));
        assert!(!trimmed.contains(&lines[100]));
        assert!(trimmed.contains(&lines[0]));
        assert!(trimmed.contains(&lines[299]));
        assert!(estimate(&trimmed) <= 400);
    }

    #[test]
    fn result_never_exceeds_budget() {
        let noisy: String = (0..500).map(|number| format!("{}error {}\n", "z".repeat(number % 13), number * 7919)).collect();
        assert!(estimate(&trim(&noisy, 50)) <= 60);
    }

    #[test]
    fn progress_bar_keeps_last_redraw() {
        assert_eq!(trim("10%\r50%\r100% done", 1000), "100% done");
    }
}
