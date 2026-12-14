//! Clear messages for the two network failures people hit most: a diverged branch and a missing login.

use std::path::Path;

use crate::git_cli::run;

const AUTH_MARKERS: [&str; 9] = [
    "Authentication failed",
    "could not read Username",
    "could not read Password",
    "terminal prompts disabled",
    "Permission denied (publickey)",
    "Invalid username or password",
    "error: 403",
    "HTTP Basic: Access denied",
    "returned error: 401",
];

pub fn is_auth_failure(message: &str) -> bool {
    AUTH_MARKERS.iter().any(|marker| message.contains(marker))
}

pub fn remote_url(top: &Path) -> String {
    run(top, ["remote", "get-url", "origin"]).map(|url| url.trim().to_string()).unwrap_or_default()
}

/// The host part of an https, ssh or scp-style remote URL; empty when there is none.
pub fn remote_host(remote: &str) -> String {
    let remote = remote.trim();
    let after_scheme = remote.split_once("://").map_or(remote, |(_, rest)| rest);
    let authority = after_scheme.split(['/', ':']).next().unwrap_or("");
    authority.rsplit('@').next().unwrap_or("").to_string()
}

pub fn is_login_message(message: &str) -> bool {
    message.contains("Git needs a login for")
}

pub fn auth_message(remote: &str) -> String {
    let host = remote_host(remote);
    let target = if host.is_empty() { "the remote".to_string() } else { host };
    format!("Git needs a login for {target}. Sign in with Git Credential Manager, or set an SSH remote.")
}

pub fn diverged_message(ahead: u32, behind: u32) -> String {
    format!("Branch diverged: {ahead} ahead, {behind} behind; rebase or merge first")
}

/// Replaces a raw login failure with the clear message. Other errors pass through.
pub fn explain_failure(top: &Path, message: String) -> String {
    if is_auth_failure(&message) { auth_message(&remote_url(top)) } else { message }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn login_failures_are_recognised() {
        assert!(is_auth_failure("fatal: could not read Username for 'https://github.com': terminal prompts disabled"));
        assert!(is_auth_failure("git@github.com: Permission denied (publickey)."));
        assert!(!is_auth_failure("fatal: not a git repository"));
    }

    #[::core::prelude::v1::test]
    fn diverged_message_has_both_counts() {
        assert_eq!(diverged_message(2, 3), "Branch diverged: 2 ahead, 3 behind; rebase or merge first");
    }

    #[::core::prelude::v1::test]
    fn auth_message_names_the_host() {
        assert_eq!(auth_message("https://example.com/a.git"), "Git needs a login for example.com. Sign in with Git Credential Manager, or set an SSH remote.");
        assert!(auth_message("").contains("the remote"));
    }

    #[::core::prelude::v1::test]
    fn host_is_found_in_every_url_style() {
        assert_eq!(remote_host("https://user@github.com/a/b.git"), "github.com");
        assert_eq!(remote_host("git@github.com:a/b.git"), "github.com");
        assert_eq!(remote_host("ssh://git@host.io:2222/a.git"), "host.io");
    }

    #[::core::prelude::v1::test]
    fn forbidden_and_unauthorized_count_as_auth() {
        assert!(is_auth_failure("fatal: unable to access 'https://x/': The requested URL returned error: 403"));
        assert!(is_auth_failure("remote: HTTP Basic: Access denied"));
        assert!(!is_auth_failure("fatal: refusing to merge unrelated histories"));
    }
}
