//! "@API can you…" -> ["API"]. Names may have spaces ("@API 2"), so the longest known name wins.

/// The known names mentioned in `text`, each once, in the order they appear. Case-insensitive; the result uses the
/// known spelling. An @ inside a word (an email address) is not a mention.
pub fn mentioned_names(text: &str, known: &[String]) -> Vec<String> {
    let mut by_length: Vec<&String> = known.iter().filter(|name| !name.is_empty()).collect();
    by_length.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices('@') {
        let before_is_word = text[..at].chars().next_back().is_some_and(|ch| ch.is_alphanumeric());
        if before_is_word {
            continue;
        }
        let rest = &text[at + 1..];
        let matched = by_length.iter().find(|name| starts_with_name(rest, name));
        if let Some(name) = matched.filter(|name| !found.iter().any(|seen| seen.eq_ignore_ascii_case(name))) {
            found.push((*name).clone());
        }
    }
    found
}

fn starts_with_name(rest: &str, name: &str) -> bool {
    let Some(head) = rest.get(..name.len()) else { return false };
    if !head.eq_ignore_ascii_case(name) {
        return false;
    }
    !rest[name.len()..].chars().next().is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
}
