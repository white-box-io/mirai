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
        // The composer writes a name with a space as @"API 2".
        let rest = text[at + 1..].strip_prefix('"').unwrap_or(&text[at + 1..]);
        let matched = by_length.iter().find(|name| starts_with_name(rest, name));
        if let Some(name) = matched.filter(|name| !found.iter().any(|seen| seen.eq_ignore_ascii_case(name))) {
            found.push((*name).clone());
        }
    }
    found
}

/// Compares char by char (lowercased), so a name with non-ASCII letters matches however it is cased.
fn starts_with_name(rest: &str, name: &str) -> bool {
    let mut rest_chars = rest.chars();
    for name_char in name.chars() {
        let Some(rest_char) = rest_chars.next() else { return false };
        if !rest_char.to_lowercase().eq(name_char.to_lowercase()) {
            return false;
        }
    }
    !rest_chars.next().is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
}
