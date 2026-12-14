use super::*;

/// A snippet transform applied to a value (a resolved variable, or nothing for placeholders).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTransform<'a> {
    pub regexp: Option<Regex>,
    pub flags: Flags,
    pub pieces: &'a [Piece],
}

impl ResolvedTransform<'_> {
    pub fn from_snippet(snippet: &TextmateSnippet, variable: usize) -> Option<ResolvedTransform<'_>> {
        let node = snippet.node(variable);
        let transform = node.transform.as_ref()?;
        Some(ResolvedTransform { regexp: transform.regexp.clone(), flags: transform.flags, pieces: &node.pieces })
    }
}

impl ResolvedTransform<'_> {
    /// Replaces matches in `value` like `String#replace` with the format string, keeping the rest.
    pub fn resolve(&self, value: &str) -> String {
        let Some(regexp) = &self.regexp else {
            return value.to_string();
        };
        let mut out = String::new();
        let mut previous = 0;
        let mut matched = false;
        for (found, groups) in regexp.find_matches(value, self.flags.global, self.flags.ignore_case) {
            matched = true;
            let start = Regex::byte_offset(value, found.start);
            let end = Regex::byte_offset(value, found.end);
            out.push_str(&value[previous..start]);
            out.push_str(&resolve_replacements(self.pieces, &groups));
            previous = end;
        }
        if !matched {
            if self.pieces.iter().any(|piece| matches!(piece, Piece::FormatString { else_value: Some(_), .. })) {
                return resolve_replacements(self.pieces, &[]);
            }
            return value.to_string();
        }
        out.push_str(&value[previous..]);
        out
    }
}

pub(super) fn resolve_replacements(pieces: &[Piece], groups: &[Option<String>]) -> String {
    let mut out = String::new();
    for piece in pieces {
        match piece {
            Piece::FormatString { index, shorthand_name: Some(shorthand_name), .. } => {
                let value = groups.get(*index).cloned().flatten().unwrap_or_default();
                out.push_str(&resolve_shorthand(shorthand_name, &value));
            }
            Piece::FormatString { index, if_value, else_value, .. } => {
                let value = groups.get(*index).cloned().flatten().unwrap_or_default();
                out.push_str(&resolve_conditional(groups, if_value, else_value, &value));
            }
            Piece::Escape(text) => out.push_str(text),
            Piece::Literal(text) => push_literal(text, groups, &mut out),
        }
    }
    out
}

/// Applies the JS function `text.replace(/\$(\d+)/g, (_, index) => m[index] || '')` a piece at a time.
pub(super) fn push_literal(text: &str, groups: &[Option<String>], out: &mut String) {
    let characters: Vec<char> = text.chars().collect();
    let mut position = 0;
    while position < characters.len() {
        if characters[position] == '$' && characters.get(position + 1).is_some_and(char::is_ascii_digit) {
            let mut end = position + 1;
            while end < characters.len() && characters[end].is_ascii_digit() {
                end += 1;
            }
            let number = characters[position + 1..end].iter().collect::<String>().parse().unwrap_or(0);
            if let Some(Some(group)) = groups.get(number) {
                out.push_str(group);
            }
            position = end;
            continue;
        }
        out.push(characters[position]);
        position += 1;
    }
}

/// Applies a format string to a value, the way `FormatString#resolve` does.
pub fn resolve_format_string(
    index: usize,
    shorthand_name: &Option<String>,
    if_value: &Option<String>,
    else_value: &Option<String>,
    value: &str,
) -> String {
    let mut groups = vec![None; index + 1];
    groups[index] = Some(value.to_string());
    match shorthand_name {
        Some(shorthand_name) => resolve_shorthand(shorthand_name, value),
        None => resolve_conditional(&groups, if_value, else_value, value),
    }
}

pub(super) fn resolve_shorthand(shorthand_name: &str, value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    match shorthand_name {
        "upcase" => locale_upper(value),
        "downcase" => value.to_lowercase(),
        "capitalize" => capitalize(value),
        "pascalcase" => to_pascal_case(value),
        "camelcase" => to_camel_case(value),
        "kebabcase" => to_kebab_case(value),
        "snakecase" => to_snake_case(value),
        _ => value.to_string(),
    }
}

pub(super) fn resolve_conditional(groups: &[Option<String>], if_value: &Option<String>, else_value: &Option<String>, value: &str) -> String {
    let mut out = String::new();
    if !value.is_empty()
        && let Some(if_value) = if_value
    {
            out.push_str(&push_literal_text(if_value, groups));
            return out;
    }
    if value.is_empty()
        && let Some(else_value) = else_value
    {
            out.push_str(&push_literal_text(else_value, groups));
            return out;
    }
    out.push_str(value);
    out
}

pub(super) fn push_literal_text(text: &str, groups: &[Option<String>]) -> String {
    let mut out = String::new();
    push_literal(text, groups, &mut out);
    out
}

/// `toLocaleUpperCase`, which unlike `toUpperCase` maps `ı` to `I`.
pub(super) fn locale_upper(value: &str) -> String {
    value.to_uppercase().replace('\u{131}', "I")
}

pub(super) fn words(value: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for character in value.chars() {
        let is_word = character.is_alphanumeric();
        if is_word {
            current.push(character);
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

pub(super) fn has_letter(value: &str) -> bool {
    value.chars().any(char::is_alphabetic)
}

/// Uppercases only the first character, like `charAt(0).toUpperCase() + substr(1)`.
pub(super) fn js_uppercase_first(value: &str) -> String {
    let mut characters = value.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    first.to_uppercase().chain(characters).collect()
}

/// Lowercases only the first character, like `charAt(0).toLowerCase() + substr(1)`.
pub(super) fn js_lowercase_first(value: &str) -> String {
    let mut characters = value.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    first.to_lowercase().chain(characters).collect()
}

pub(super) fn capitalize(value: &str) -> String {
    js_uppercase_first(value)
}

pub(super) fn to_pascal_case(value: &str) -> String {
    words(value).iter().map(|word| js_uppercase_first(word)).collect()
}

pub(super) fn to_camel_case(value: &str) -> String {
    let mut out = String::new();
    for (index, word) in words(value).iter().enumerate() {
        if index == 0 {
            out.push_str(&js_lowercase_first(word));
        } else {
            out.push_str(&js_uppercase_first(word));
        }
    }
    out
}

pub(super) fn to_snake_case(value: &str) -> String {
    let mut out = String::new();
    let characters: Vec<char> = value.chars().collect();
    for (position, character) in characters.iter().enumerate() {
        let previous_is_lower = position > 0 && characters[position - 1].is_lowercase();
        if previous_is_lower && character.is_uppercase() {
            out.push('_');
        }
        if character.is_whitespace() || *character == '-' {
            out.push('_');
        } else {
            out.push(*character);
        }
    }
    out.to_lowercase()
}

pub(super) fn trim_edge_underscores(value: &str) -> String {
    value.trim_matches(|c: char| c == '_' || is_js_space(c)).to_string()
}

pub(super) fn to_kebab_case(value: &str) -> String {
    if !value.chars().any(|character| character.is_alphanumeric()) {
        return value.to_string();
    }
    if !has_letter(value) {
        return value
            .trim()
            .to_lowercase()
            .trim_matches('_')
            .split([' ', '\t', '\n', '\r', '_', '\u{000b}', '\u{000c}', '\u{00a0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}', '\u{feff}'])
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join("-");
    }
    let cleaned: String = trim_edge_underscores(value).chars().filter(|c| !is_js_space(*c)).collect();
    split_fancy_words(&cleaned).iter().map(|word| word.to_lowercase()).collect::<Vec<_>>().join("-")
}

pub(super) fn is_js_space(character: char) -> bool {
    character.is_whitespace() || character == '\u{feff}'
}

pub(super) fn is_separator(character: char) -> bool {
    is_js_space(character) || character == '_' || character == '-'
}

/// Splits like the `kebabcase` word regex in VS Code: `ABar` -> `A`, `Bar`; `bar42` stays whole.
pub(super) fn split_fancy_words(value: &str) -> Vec<String> {
    let characters: Vec<char> = value.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    let mut position = 0;
    while position < characters.len() {
        let character = characters[position];
        if is_separator(character) {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            position += 1;
            continue;
        }
        if character.is_numeric() {
            while position < characters.len() && characters[position].is_numeric() {
                current.push(characters[position]);
                position += 1;
            }
            continue;
        }
        if character.is_uppercase() {
            let mut run = 0;
            while position + run < characters.len() && characters[position + run].is_uppercase() {
                run += 1;
            }
            if run >= 2 {
                let next_is_lower = characters.get(position + run).is_some_and(|c| c.is_lowercase());
                let take = if next_is_lower { run - 1 } else { run };
                for step in 0..take {
                    current.push(characters[position + step]);
                }
                position += take;
                continue;
            }
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            current.push(character);
            position += 1;
            while position < characters.len() && characters[position].is_numeric() {
                current.push(characters[position]);
                position += 1;
            }
            continue;
        }
        while position < characters.len() && characters[position].is_lowercase() {
            current.push(characters[position]);
            position += 1;
        }
        while position < characters.len() && characters[position].is_numeric() {
            current.push(characters[position]);
            position += 1;
        }
        // Characters alphabetic but neither upper nor lower (e.g. CJK): advance one step.
        if position < characters.len()
            && !is_separator(characters[position])
            && !characters[position].is_numeric()
            && !characters[position].is_uppercase()
            && !characters[position].is_lowercase()
        {
            current.push(characters[position]);
            position += 1;
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}


// ---------------------------------------------------------------------------------------------
// A small regex engine, enough for VS Code's snippet examples
// ---------------------------------------------------------------------------------------------
