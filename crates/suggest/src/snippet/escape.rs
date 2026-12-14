use super::*;

pub fn escape(value: &str) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if character == '$' || character == '}' || character == '\\' {
            out.push('\\');
        }
        out.push(character);
    }
    out
}

pub(super) fn escape_choice(value: &str) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if character == '|' || character == ',' || character == '\\' {
            out.push('\\');
        }
        out.push(character);
    }
    out
}

pub(super) fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut characters = value.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\\'
            && let Some(next) = characters.peek()
            && (*next == '$' || *next == '}' || *next == '\\')
        {
                    out.push(*next);
                    characters.next();
                    continue;
        }
        out.push(character);
    }
    out
}

/// Expands a snippet: the plain text plus its tab stops in order (1, 2, ..., then 0).
pub fn expand(snippet_text: &str) -> (String, Vec<Vec<Range<usize>>>) {
    let mut parser = SnippetParser::new();
    let snippet = parser.parse(snippet_text, true, false);
    (snippet.to_plain_text(), snippet.tab_stops())
}

// ---------------------------------------------------------------------------------------------
// Transforms
// ---------------------------------------------------------------------------------------------
