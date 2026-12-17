//! The glob patterns of document selectors: `*`, `**`, `?` and `{a,b}`.

/// A pattern without a slash matches the file name; one with a slash matches the whole path.
pub fn glob_matches(pattern: &str, path: &str) -> bool {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches('/');
    let target = if pattern.contains('/') { path } else { path.rsplit('/').next().unwrap_or(path) };
    let text: Vec<char> = target.chars().collect();
    expand_braces(pattern.trim_start_matches('/')).iter().any(|alternative| {
        let pattern: Vec<char> = alternative.chars().collect();
        matches_from(&pattern, &text)
    })
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let Some(open) = pattern.find('{') else { return vec![pattern.to_owned()] };
    let Some(close) = matching_brace(pattern, open) else { return vec![pattern.to_owned()] };
    let (before, inside, after) = (&pattern[..open], &pattern[open + 1..close], &pattern[close + 1..]);
    let mut expanded = Vec::new();
    for option in split_top_level(inside) {
        for rest in expand_braces(&format!("{option}{after}")) {
            expanded.push(format!("{before}{rest}"));
        }
    }
    expanded
}

fn matching_brace(pattern: &str, open: usize) -> Option<usize> {
    let mut depth = 0;
    for (index, character) in pattern.char_indices().skip_while(|(index, _)| *index < open) {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level(text: &str) -> Vec<&str> {
    let (mut parts, mut depth, mut start) = (Vec::new(), 0, 0);
    for (index, character) in text.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn matches_from(pattern: &[char], text: &[char]) -> bool {
    match pattern.first() {
        None => text.is_empty(),
        Some('*') if pattern.get(1) == Some(&'*') => {
            let rest = pattern.iter().position(|character| *character != '*').map_or(&pattern[pattern.len()..], |at| &pattern[at..]);
            let (rest, at_segment_start_only) = match rest.first() {
                Some('/') => (&rest[1..], true),
                _ => (rest, false),
            };
            (0..=text.len()).any(|at| (!at_segment_start_only || at == 0 || text[at - 1] == '/') && matches_from(rest, &text[at..]))
        }
        Some('*') => {
            let rest = &pattern[1..];
            let reach = text.iter().position(|character| *character == '/').unwrap_or(text.len());
            (0..=reach).any(|at| matches_from(rest, &text[at..]))
        }
        Some('?') => text.first().is_some_and(|character| *character != '/') && matches_from(&pattern[1..], &text[1..]),
        Some(literal) => text.first() == Some(literal) && matches_from(&pattern[1..], &text[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_extensions_anywhere() {
        assert!(glob_matches("**/*.js", "/c:/proj/src/a.js"));
        assert!(glob_matches("**/*.js", "a.js"));
        assert!(!glob_matches("**/*.js", "/proj/a.jsx"));
        assert!(glob_matches("*.js", "/proj/src/a.js"));
    }

    #[test]
    fn expands_braces() {
        assert!(glob_matches("**/*.{ts,tsx}", "/p/a.tsx"));
        assert!(!glob_matches("**/*.{ts,tsx}", "/p/a.js"));
    }

    #[test]
    fn star_stays_inside_a_segment() {
        assert!(glob_matches("src/*/a.js", "/src/x/a.js"));
        assert!(!glob_matches("src/*/a.js", "/src/x/y/a.js"));
        assert!(glob_matches("src/**/a.js", "/src/x/y/a.js"));
    }
}
