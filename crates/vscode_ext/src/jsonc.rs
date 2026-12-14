//! VS Code's settings, themes and language files are JSON with comments and trailing commas.

use anyhow::Result;
use serde_json::Value;

/// The text with `//` and `/* */` comments and trailing commas removed, strings left alone.
pub fn strip_jsonc(text: &str) -> String {
    let without_comments = strip_comments(text.strip_prefix('\u{feff}').unwrap_or(text));
    strip_trailing_commas(&without_comments)
}

/// Parses JSON with comments.
pub fn parse_jsonc(text: &str) -> Result<Value> {
    Ok(serde_json::from_str(&strip_jsonc(text))?)
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let (mut in_string, mut escaped) = (false, false);
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut previous = '\0';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    if next == '\n' {
                        out.push('\n');
                    }
                    previous = next;
                }
                out.push(' ');
            }
            _ => out.push(c),
        }
    }
    out
}

fn strip_trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut in_string, mut escaped) = (false, false);
    for (index, &c) in chars.iter().enumerate() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
        } else if c == '"' {
            in_string = true;
        } else if c == ',' {
            let next = chars[index + 1..].iter().find(|next| !next.is_whitespace());
            if matches!(next, Some('}' | ']') | None) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_comments_and_trailing_commas_but_not_inside_strings() {
        let text = "{\n  // a comment\n  \"url\": \"http://x//y\", /* block\n comment */ \"list\": [1, 2,],\n  \"s\": \"a, ]\",\n}";
        let value = parse_jsonc(text).unwrap();
        assert_eq!(value["url"], "http://x//y");
        assert_eq!(value["list"], serde_json::json!([1, 2]));
        assert_eq!(value["s"], "a, ]");
    }

    #[test]
    fn keeps_escaped_quotes() {
        let value = parse_jsonc(r#"{"a": "say \"hi\" // not a comment"}"#).unwrap();
        assert_eq!(value["a"], "say \"hi\" // not a comment");
    }
}
