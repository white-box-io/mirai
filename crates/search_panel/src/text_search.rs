//! Finding and replacing text in one string, line by line.

use regex::{Regex, RegexBuilder};
use std::ops::Range;

const PREVIEW_MAX_BYTES: usize = 240;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// One line with matches: its number (from 1), a trimmed preview and the match ranges inside the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineMatch {
    pub line_number: usize,
    pub preview: String,
    pub ranges: Vec<Range<usize>>,
    pub match_count: usize,
}

pub fn build_regex(query: &str, options: SearchOptions) -> Result<Regex, String> {
    let body = if options.regex { query.to_string() } else { regex::escape(query) };
    let pattern = if options.whole_word { format!(r"\b(?:{body})\b") } else { body };
    RegexBuilder::new(&pattern)
        .case_insensitive(!options.case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|error| error.to_string())
}

/// The matching lines of `text`. None when `should_stop` turned true part way (the search was cancelled).
pub fn find_line_matches_until(text: &str, regex: &Regex, should_stop: impl Fn() -> bool) -> Option<Vec<LineMatch>> {
    let mut matches = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if should_stop() {
            return None;
        }
        let found: Vec<Range<usize>> = regex.find_iter(line).filter(|found| !found.is_empty()).map(|found| found.range()).collect();
        if !found.is_empty() {
            matches.push(line_match(index + 1, line, found));
        }
    }
    Some(matches)
}

#[cfg(test)]
pub fn find_line_matches(text: &str, regex: &Regex) -> Vec<LineMatch> {
    find_line_matches_until(text, regex, || false).unwrap_or_default()
}

fn line_match(line_number: usize, line: &str, found: Vec<Range<usize>>) -> LineMatch {
    let match_count = found.len();
    let indent = line.len() - line.trim_start().len();
    let visible_end = floor_char_boundary(line, (indent + PREVIEW_MAX_BYTES).min(line.len()));
    let preview = line[indent..visible_end].trim_end().to_string();
    let ranges = found
        .into_iter()
        .filter(|range| range.start >= indent && range.start - indent < preview.len())
        .map(|range| (range.start - indent)..(range.end - indent).min(preview.len()))
        .collect();
    LineMatch { line_number, preview, ranges, match_count }
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// The text with every match replaced, and how many were replaced. `expand_groups` turns `$1` into capture group 1.
#[cfg(test)]
pub fn replace_text(text: &str, regex: &Regex, replacement: &str, expand_groups: bool) -> (String, usize) {
    replace_text_on(text, regex, replacement, expand_groups, None)
}

/// Like `replace_text`, but only on the 1-based `only_line` when given.
pub fn replace_text_on(text: &str, regex: &Regex, replacement: &str, expand_groups: bool, only_line: Option<usize>) -> (String, usize) {
    let mut output = String::with_capacity(text.len());
    let mut count = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        if only_line.is_some_and(|wanted| wanted != index + 1) {
            output.push_str(line);
            continue;
        }
        count += replace_in_line(line, regex, replacement, expand_groups, &mut output);
    }
    (output, count)
}

fn replace_in_line(line: &str, regex: &Regex, replacement: &str, expand_groups: bool, output: &mut String) -> usize {
    let (body, line_ending) = split_line_ending(line);
    let mut copied_until = 0;
    let mut count = 0;
    for captures in regex.captures_iter(body) {
        let Some(whole) = captures.get(0).filter(|whole| !whole.is_empty()) else { continue };
        output.push_str(&body[copied_until..whole.start()]);
        if expand_groups {
            captures.expand(replacement, output);
        } else {
            output.push_str(replacement);
        }
        copied_until = whole.end();
        count += 1;
    }
    output.push_str(&body[copied_until..]);
    output.push_str(line_ending);
    count
}

fn split_line_ending(line: &str) -> (&str, &str) {
    let Some(without_newline) = line.strip_suffix('\n') else { return (line, "") };
    let body = without_newline.strip_suffix('\r').unwrap_or(without_newline);
    line.split_at(body.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regex(query: &str, options: SearchOptions) -> Regex {
        build_regex(query, options).unwrap()
    }

    #[test]
    fn plain_query_is_escaped_and_case_insensitive_by_default() {
        let found = find_line_matches("a.b\naxb\nA.B", &regex("a.b", SearchOptions::default()));
        let lines: Vec<usize> = found.iter().map(|line| line.line_number).collect();
        assert_eq!(lines, vec![1, 3]);
    }

    #[test]
    fn case_sensitive_skips_other_case() {
        let options = SearchOptions { case_sensitive: true, ..Default::default() };
        let found = find_line_matches("Foo\nfoo", &regex("foo", options));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line_number, 2);
    }

    #[test]
    fn whole_word_ignores_longer_words() {
        let options = SearchOptions { whole_word: true, ..Default::default() };
        let found = find_line_matches("cat concat cat", &regex("cat", options));
        assert_eq!(found[0].ranges, vec![0..3, 11..14]);
    }

    #[test]
    fn regex_mode_reads_the_query_as_a_pattern() {
        let options = SearchOptions { regex: true, ..Default::default() };
        let found = find_line_matches("id 12 and 7", &regex(r"\d+", options));
        assert_eq!(found[0].ranges, vec![3..5, 10..11]);
        assert_eq!(found[0].match_count, 2);
    }

    #[test]
    fn cancel_stops_inside_one_file() {
        let seen = std::cell::Cell::new(0);
        let stop_after_two_lines = || {
            seen.set(seen.get() + 1);
            seen.get() > 2
        };
        let found = find_line_matches_until("a\na\na\na", &regex("a", SearchOptions::default()), stop_after_two_lines);
        assert_eq!(found, None);
        assert_eq!(seen.get(), 3);
    }

    #[test]
    fn invalid_regex_is_an_error() {
        let options = SearchOptions { regex: true, ..Default::default() };
        assert!(build_regex("(", options).is_err());
    }

    #[test]
    fn empty_matches_are_ignored() {
        let options = SearchOptions { regex: true, ..Default::default() };
        assert!(find_line_matches("bbb", &regex("a*", options)).is_empty());
    }

    #[test]
    fn preview_drops_indent_and_shifts_ranges() {
        let found = find_line_matches("    let value = 1;", &regex("value", SearchOptions::default()));
        assert_eq!(found[0].preview, "let value = 1;");
        assert_eq!(found[0].ranges, vec![4..9]);
    }

    #[test]
    fn long_lines_are_cut_on_a_char_boundary() {
        let line = format!("{}needle", "\u{e9}".repeat(300));
        let found = find_line_matches(&line, &regex("needle", SearchOptions::default()));
        assert!(found[0].preview.len() <= PREVIEW_MAX_BYTES);
        assert!(found[0].ranges.is_empty());
        assert_eq!(found[0].match_count, 1);
    }

    #[test]
    fn replace_keeps_line_endings_and_counts() {
        let (text, count) = replace_text("a a\r\nb\r\na", &regex("a", SearchOptions::default()), "x", false);
        assert_eq!(text, "x x\r\nb\r\nx");
        assert_eq!(count, 3);
    }

    #[test]
    fn replace_end_anchor_works_before_crlf() {
        let options = SearchOptions { regex: true, ..Default::default() };
        let (text, count) = replace_text("one\r\ntwo\r\n", &regex("o$", options), "0", false);
        assert_eq!(text, "one\r\ntw0\r\n");
        assert_eq!(count, 1);
    }

    #[test]
    fn replace_never_touches_the_carriage_return() {
        let options = SearchOptions { regex: true, ..Default::default() };
        let (text, count) = replace_text("a\r\nb\r\n", &regex(r"\s+$", options), "", false);
        assert_eq!(text, "a\r\nb\r\n");
        assert_eq!(count, 0);
    }

    #[test]
    fn replace_expands_groups_only_in_regex_mode() {
        let options = SearchOptions { regex: true, ..Default::default() };
        let pattern = regex(r"(\w+)-(\w+)", options);
        assert_eq!(replace_text("ab-cd", &pattern, "$2-$1", true).0, "cd-ab");
        assert_eq!(replace_text("ab-cd", &pattern, "$2-$1", false).0, "$2-$1");
    }

    #[test]
    fn replace_with_nothing_changes_nothing() {
        let (text, count) = replace_text("hello", &regex("zzz", SearchOptions::default()), "x", false);
        assert_eq!((text.as_str(), count), ("hello", 0));
    }
}
