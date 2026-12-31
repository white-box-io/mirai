//! `mirai://<extension>/…` links: Windows starts mirai.exe with one when a browser opens it (an extension's sign-in
//! coming back). A second mirai.exe posts the link to mirai-mcp's `/open`, which queues it here; the window hands
//! the queue to the extension hosts each time the hub changes, like `open_request`.

use std::sync::{Mutex, MutexGuard};

/// The link scheme Mirai registers with Windows (`vscode_exthost::session::URL_PROTOCOL`).
pub const SCHEME: &str = "mirai";

static QUEUE: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn queue() -> MutexGuard<'static, Vec<String>> {
    QUEUE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn push(uri: String) {
    queue().push(uri);
}

pub fn take() -> Vec<String> {
    std::mem::take(&mut *queue())
}

/// The link when `argument` is a `mirai://` link (Windows passes it quoted), else `None`.
pub fn app_link(argument: &str) -> Option<String> {
    let argument = argument.trim().trim_matches('"');
    let (scheme, rest) = argument.split_once("://")?;
    (scheme.eq_ignore_ascii_case(SCHEME) && !rest.is_empty()).then(|| argument.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_mirai_links_count() {
        assert_eq!(app_link("\"mirai://Codeium.codeium#access_token=x\"").as_deref(), Some("mirai://Codeium.codeium#access_token=x"));
        assert_eq!(app_link("MIRAI://pub.ext/cb").as_deref(), Some("MIRAI://pub.ext/cb"));
        assert!(app_link("https://example.com").is_none());
        assert!(app_link(r"C:\projects").is_none());
        assert!(app_link("mirai://").is_none());
    }
}
