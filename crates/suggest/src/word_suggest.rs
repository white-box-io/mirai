//! VS Code word-based suggestions, ported from `vs/editor/common/core/wordHelper.ts`
//! and `$textualSuggest` in `vs/editor/common/services/editorWebWorker.ts`.

use std::collections::HashSet;

pub const DEFAULT_SUGGESTIONS_LIMIT: usize = 10_000;

const USUAL_WORD_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordAtPosition {
    pub word: String,
    /// 1-based start column.
    pub start_column: usize,
    /// 1-based exclusive end column.
    pub end_column: usize,
}

fn is_word_separator(c: char) -> bool {
    c.is_whitespace() || USUAL_WORD_SEPARATORS.contains(c)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Scans `text` for the next token matching VS Code's `DEFAULT_WORD_REGEXP`:
/// `(-?\d*\.\d\w*)|([^USUAL_WORD_SEPARATORS\s]+)`
/// Returns `(char_start, char_end, slice)` in `text`.
fn next_word_token(chars: &[char], from: usize) -> Option<(usize, usize)> {
    let len = chars.len();
    let mut i = from;
    while i < len {
        // Branch 1: -?\d*\.\d\w*
        let mut j = i;
        if chars[j] == '-' {
            j += 1;
        }
        while j < len && chars[j].is_ascii_digit() {
            j += 1;
        }
        if j + 1 < len && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
            j += 2;
            while j < len && is_word_char(chars[j]) {
                j += 1;
            }
            return Some((i, j));
        }

        // Branch 2: [^\sUSUAL_WORD_SEPARATORS]+
        if !is_word_separator(chars[i]) {
            let mut end = i + 1;
            while end < len && !is_word_separator(chars[end]) {
                end += 1;
            }
            return Some((i, end));
        }

        i += 1;
    }
    None
}

fn is_js_number(word: &str) -> bool {
    let trimmed = word.trim();
    if trimmed.is_empty() {
        return true;
    }
    trimmed.parse::<f64>().is_ok()
}

/// Collects unique non-numeric words from `text` in order of appearance,
/// skipping `current_word`, up to `limit` words.
/// Matches VS Code's `$textualSuggest` in `editorWebWorker.ts`.
pub fn words_in_text(text: &str, current_word: Option<&str>, limit: usize) -> Vec<String> {
    if limit == 0 {
        return Vec::new();
    }

    let chars: Vec<char> = text.chars().collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut result: Vec<String> = Vec::new();
    let mut cursor = 0;

    while let Some((start, end)) = next_word_token(&chars, cursor) {
        cursor = end;
        let word: String = chars[start..end].iter().collect();
        if current_word == Some(word.as_str()) || is_js_number(&word) {
            continue;
        }
        if seen.insert(word.clone()) {
            result.push(word);
            if result.len() >= limit {
                break;
            }
        }
    }

    result
}

/// Finds the word at 1-based `column` in `text` (offset by `text_offset` chars),
/// matching VS Code's `getWordAtText` with `DEFAULT_WORD_REGEXP`.
pub fn get_word_at_text(column: usize, text: &str, text_offset: usize) -> Option<WordAtPosition> {
    if column < 1 + text_offset {
        return None;
    }
    let pos = column - 1 - text_offset;
    let chars: Vec<char> = text.chars().collect();
    let mut cursor = 0;

    while let Some((start, end)) = next_word_token(&chars, cursor) {
        if start <= pos && pos <= end {
            let word: String = chars[start..end].iter().collect();
            return Some(WordAtPosition {
                word,
                start_column: text_offset + 1 + start,
                end_column: text_offset + 1 + end,
            });
        }
        if start > pos {
            break;
        }
        cursor = end;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_in_text_basic_dedupe_and_order() {
        let text = "foo bar foo baz 123 -4.5 qux";
        let words = words_in_text(text, Some("bar"), DEFAULT_SUGGESTIONS_LIMIT);
        assert_eq!(words, vec!["foo", "baz", "qux"]);
    }

    #[test]
    fn words_in_text_respects_limit() {
        let text = "alpha beta gamma delta";
        let words = words_in_text(text, None, 2);
        assert_eq!(words, vec!["alpha", "beta"]);
    }

    #[test]
    fn words_in_text_skips_numbers_keeps_alnum_with_digits() {
        let text = "42 3.14 -0.5 v1 foo2bar _private";
        let words = words_in_text(text, None, 100);
        assert_eq!(words, vec!["v1", "foo2bar", "_private"]);
    }

    #[test]
    fn words_in_text_unicode_letters() {
        let text = "café naïve café";
        let words = words_in_text(text, None, 100);
        assert_eq!(words, vec!["café", "naïve"]);
    }

    #[test]
    fn get_word_at_text_basic() {
        let text = "hello world";
        assert_eq!(
            get_word_at_text(1, text, 0),
            Some(WordAtPosition {
                word: "hello".to_string(),
                start_column: 1,
                end_column: 6,
            })
        );
        assert_eq!(
            get_word_at_text(6, text, 0),
            Some(WordAtPosition {
                word: "hello".to_string(),
                start_column: 1,
                end_column: 6,
            })
        );
        assert_eq!(
            get_word_at_text(7, text, 0),
            Some(WordAtPosition {
                word: "world".to_string(),
                start_column: 7,
                end_column: 12,
            })
        );
    }

    #[test]
    fn get_word_at_text_with_offset_and_separators() {
        let text = "foo.bar(baz)";
        assert_eq!(
            get_word_at_text(5, text, 0),
            Some(WordAtPosition {
                word: "bar".to_string(),
                start_column: 5,
                end_column: 8,
            })
        );
        assert_eq!(
            get_word_at_text(15, text, 10),
            Some(WordAtPosition {
                word: "bar".to_string(),
                start_column: 15,
                end_column: 18,
            })
        );
    }

    #[test]
    fn get_word_at_text_decimal_number() {
        let text = "let x = -12.34;";
        assert_eq!(
            get_word_at_text(11, text, 0),
            Some(WordAtPosition {
                word: "-12.34".to_string(),
                start_column: 9,
                end_column: 15,
            })
        );
    }
}
