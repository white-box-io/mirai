//! "@API can you…" -> ["API"]. Names may have spaces ("@API 2"), so the longest known name wins.
//! Groups: "@all" wakes everyone, "@backend" every member whose role is Backend.

use crate::{Team, YOU};

/// The group mention that wakes every member (and pings you).
pub const ALL: &str = "all";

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

/// "Log reader" -> "log-reader": how a role is written after @.
pub fn role_tag(role: &str) -> String {
    role.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

impl Team {
    /// (tag, member names) for every role shared by active members, e.g. ("backend", ["API", "Tester"]).
    /// A tag that is also a member's name ("leader") is left out, so the name wins.
    pub fn role_groups(&self) -> Vec<(String, Vec<String>)> {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for member in self.active_members() {
            let tag = role_tag(&member.role);
            if tag.is_empty() || tag == ALL || self.member_by_name(&tag).is_some() || tag.eq_ignore_ascii_case(YOU) {
                continue;
            }
            match groups.iter_mut().find(|(known, _)| *known == tag) {
                Some((_, names)) => names.push(member.name.clone()),
                None => groups.push((tag, vec![member.name.clone()])),
            }
        }
        groups
    }

    /// Who a text mentions, groups expanded: @all = every active member but the writer, and you;
    /// @backend = the members with that role. Each name once, in order.
    pub fn expand_mentions(&self, text: &str, from: &str) -> Vec<String> {
        let groups = self.role_groups();
        let mut known = self.mention_names();
        known.push(ALL.to_string());
        known.extend(groups.iter().map(|(tag, _)| tag.clone()));
        let mut names: Vec<String> = Vec::new();
        let mut add = |name: &str| {
            if !names.iter().any(|seen| seen.eq_ignore_ascii_case(name)) {
                names.push(name.to_string());
            }
        };
        for mentioned in mentioned_names(text, &known) {
            if mentioned.eq_ignore_ascii_case(ALL) {
                for member in self.active_members().filter(|member| !member.name.eq_ignore_ascii_case(from)) {
                    add(&member.name);
                }
                add(YOU);
            } else if let Some((_, members)) = groups.iter().find(|(tag, _)| tag.eq_ignore_ascii_case(&mentioned)) {
                for name in members.iter().filter(|name| !name.eq_ignore_ascii_case(from)) {
                    add(name);
                }
            } else {
                add(&mentioned);
            }
        }
        names
    }
}
