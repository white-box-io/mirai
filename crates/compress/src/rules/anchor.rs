//! A rule picks a command by its first word, so every top-level branch of its regex must start with `^`.
//! Otherwise it would match a path or an argument in the middle of a command line.

pub fn is_fully_anchored(pattern: &str) -> bool {
    top_level_branches(pattern)
        .iter()
        .all(|branch| strip_inline_flags(branch).starts_with('^'))
}

fn strip_inline_flags(branch: &str) -> &str {
    let Some(rest) = branch.strip_prefix("(?") else {
        return branch;
    };
    let Some(end) = rest.find(')') else {
        return branch;
    };
    if rest[..end].chars().all(|c| "imsuxU-".contains(c)) {
        &rest[end + 1..]
    } else {
        branch
    }
}

fn top_level_branches(pattern: &str) -> Vec<&str> {
    let mut branches = Vec::new();
    let mut depth = 0usize;
    let mut escaped = false;
    let mut in_class = false;
    let mut start = 0usize;

    for (index, character) in pattern.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '[' if !in_class => in_class = true,
            ']' if in_class => in_class = false,
            '(' if !in_class => depth += 1,
            ')' if !in_class => depth = depth.saturating_sub(1),
            '|' if !in_class && depth == 0 => {
                branches.push(&pattern[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    branches.push(&pattern[start..]);
    branches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn anchored_patterns() {
        assert!(is_fully_anchored("^make\\b"));
        assert!(is_fully_anchored("^(gcc|g\\+\\+)\\b"));
        assert!(is_fully_anchored("(?i)^make|^gmake"));
    }

    #[::core::prelude::v1::test]
    fn unanchored_branch_is_rejected() {
        assert!(!is_fully_anchored("^make|ninja"));
        assert!(!is_fully_anchored("make"));
    }
}
