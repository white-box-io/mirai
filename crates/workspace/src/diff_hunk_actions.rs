//! Where a local git diff lives and what can be done with one hunk of it (stage or revert).

use std::path::PathBuf;

/// Where a local working-copy diff lives, so a hunk can be applied with git.
#[derive(Clone)]
pub(crate) struct LocalRepo {
    pub(crate) top: PathBuf,
    pub(crate) path: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HunkAction {
    Stage,
    Revert,
}

/// Only the HEAD against working copy diff can be staged or reverted; commit diffs cannot.
pub(crate) fn is_working_copy_title(title: &str) -> bool {
    title.ends_with("working copy")
}

pub(crate) fn path_from_title(title: &str) -> &str {
    title.split("  ").next().unwrap_or(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn only_working_copy_titles_allow_actions() {
        assert!(is_working_copy_title("src/a.rs  HEAD \u{2194} working copy"));
        assert!(!is_working_copy_title("src/a.rs  1a2b3c4"));
        assert_eq!(path_from_title("src/a.rs  HEAD \u{2194} working copy"), "src/a.rs");
    }
}
