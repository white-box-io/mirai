use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

static ANSI_SEQUENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").expect("valid ansi regex")
});

pub fn strip_ansi(text: &str) -> Cow<'_, str> {
    if !text.contains('\x1b') {
        return Cow::Borrowed(text);
    }
    ANSI_SEQUENCE.replace_all(text, "")
}

/// Removes colour codes and keeps only the last redraw of lines rewritten with `\r`.
pub fn clean(text: &str) -> Cow<'_, str> {
    let without_ansi = strip_ansi(text);
    match resolve_carriage_returns(&without_ansi) {
        Some(resolved) => Cow::Owned(resolved),
        None => without_ansi,
    }
}

fn resolve_carriage_returns(text: &str) -> Option<String> {
    if !text.contains('\r') {
        return None;
    }
    let lines: Vec<&str> = text.split('\n').map(last_carriage_segment).collect();
    Some(lines.join("\n"))
}

fn last_carriage_segment(line: &str) -> &str {
    let trimmed = line.trim_end_matches('\r');
    trimmed
        .rsplit('\r')
        .find(|segment| !segment.is_empty())
        .unwrap_or("")
}

pub fn truncate_chars(line: &str, max_chars: usize) -> String {
    match line.char_indices().nth(max_chars) {
        None => line.to_string(),
        Some(_) => {
            let keep = max_chars.saturating_sub(3);
            let cut: String = line.chars().take(keep).collect();
            format!("{cut}...")
        }
    }
}

pub fn contains_ignore_case(text: &str, needle: &str) -> bool {
    let needle_bytes = needle.as_bytes();
    if needle_bytes.is_empty() {
        return true;
    }
    text.as_bytes()
        .windows(needle_bytes.len())
        .any(|window| window.eq_ignore_ascii_case(needle_bytes))
}

pub fn has_line_starting_with(text: &str, prefix: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim_start();
        trimmed.len() >= prefix.len()
            && trimmed.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn strips_colour_codes() {
        assert_eq!(strip_ansi("\x1b[31mError\x1b[0m"), "Error");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[::core::prelude::v1::test]
    fn keeps_last_redraw_of_a_line() {
        assert_eq!(clean("10%\r50%\r100%\ndone\r\n"), "100%\ndone\n");
    }

    #[::core::prelude::v1::test]
    fn truncates_by_chars_not_bytes() {
        assert_eq!(truncate_chars("héllo wörld", 8), "héllo...");
        assert_eq!(truncate_chars("short", 8), "short");
    }

    #[::core::prelude::v1::test]
    fn finds_words_ignoring_case() {
        assert!(contains_ignore_case("Test FAILED", "failed"));
        assert!(!contains_ignore_case("all good", "error"));
        assert!(has_line_starting_with("  Warning: x", "warning"));
    }
}
