//! File references in a thread (markdown links, tool rows, changed files) open in the built-in editor.

use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::{MiraiWindow, NoticeExt as _};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    External(String),
    File { path: PathBuf, line: Option<u32> },
    Folder(PathBuf),
    Missing(String),
    Ignore,
}

/// Decides what a link or path from a thread points at. Relative paths start at the thread's folder.
pub(crate) fn resolve_link(raw: &str, cwd: &Path) -> LinkTarget {
    let raw = raw.trim();
    if is_external(raw) {
        return LinkTarget::External(raw.to_string());
    }
    let without_scheme = strip_file_scheme(raw);
    let (without_anchor, anchor_line) = split_line_anchor(&without_scheme);
    let decoded = percent_decode(without_anchor);
    let (clean, suffix_line) = split_line_suffix(&decoded);
    if clean.is_empty() {
        return LinkTarget::Ignore;
    }
    let path = Path::new(clean);
    let full = if path.is_absolute() { path.to_path_buf() } else { cwd.join(path) };
    if full.is_file() {
        LinkTarget::File { path: full, line: anchor_line.or(suffix_line) }
    } else if full.is_dir() {
        LinkTarget::Folder(full)
    } else {
        LinkTarget::Missing(clean.to_string())
    }
}

fn is_external(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("file:") {
        return false;
    }
    lower.starts_with("mailto:") || lower.contains("://")
}

/// http and https pages, which Mirai's built-in browser can show.
pub(crate) fn is_web_page(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// `file:///F:/a/b` -> `F:/a/b`, `file:///home/a` -> `/home/a`.
fn strip_file_scheme(raw: &str) -> String {
    let Some(rest) = raw.get(..5).filter(|scheme| scheme.eq_ignore_ascii_case("file:")).map(|_| &raw[5..]) else {
        return raw.to_string();
    };
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let drive_after_slash = bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    if drive_after_slash { rest[1..].to_string() } else { rest.to_string() }
}

/// `file.rs#L12` or `file.rs#L12-L20` -> (`file.rs`, Some(12)).
fn split_line_anchor(text: &str) -> (&str, Option<u32>) {
    let Some((before, anchor)) = text.split_once('#') else { return (text, None) };
    let digits: String = anchor.strip_prefix('L').unwrap_or("").chars().take_while(char::is_ascii_digit).collect();
    (before, digits.parse().ok())
}

/// `file.rs:12` or `file.rs:12:5` -> (`file.rs`, Some(12)). A drive letter like `F:` stays.
fn split_line_suffix(text: &str) -> (&str, Option<u32>) {
    let mut rest = text;
    let mut line = None;
    for _ in 0..2 {
        let Some((head, tail)) = rest.rsplit_once(':') else { break };
        let is_number = !tail.is_empty() && tail.bytes().all(|byte| byte.is_ascii_digit());
        if !is_number || head.len() < 2 {
            break;
        }
        line = tail.parse().ok();
        rest = head;
    }
    (rest, line)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok()).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(value)) => {
                decoded.push(value);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

impl MiraiWindow {
    fn selected_thread_folder(&self) -> PathBuf {
        let hub = self.hub.read();
        let thread_folder = self.selected_thread.as_deref().and_then(|thread_id| hub.thread(thread_id)).map(|thread| thread.cwd.clone());
        PathBuf::from(thread_folder.filter(|folder| !folder.is_empty()).unwrap_or_else(|| hub.working_folder.clone()))
    }

    /// A link or path clicked in a thread: web links go to the browser, files to the editor, folders to the project panel.
    pub(crate) fn open_reference(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        match resolve_link(raw, &self.selected_thread_folder()) {
            // Web pages open in Mirai's own browser tab; mailto and other schemes still go to the system.
            LinkTarget::External(url) if is_web_page(&url) => self.new_browser_tab(Some(url), window, cx),
            LinkTarget::External(url) => cx.open_url(&url),
            LinkTarget::File { path, line } => self.open_file_at(path, line, window, cx),
            LinkTarget::Folder(folder) => self.project_panel.update(cx, |panel, cx| panel.reveal(&folder, cx)),
            LinkTarget::Missing(missing) => self.hub.read_notice(format!("file not found: {missing}")),
            LinkTarget::Ignore => {}
        }
        cx.notify();
    }

    pub(crate) fn open_file_at(&mut self, path: PathBuf, line: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        crate::file_finder::remember_recent(&path);
        self.editor_pane.update(cx, |pane, cx| pane.open_at_line(path, line, window, cx));
        self.open_dock_pane(crate::dock_tabs::DockPane::Explorer, cx);
        self.show_editor_notice(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_folder() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-links-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("sub dir")).unwrap();
        std::fs::write(folder.join("a.md"), "x").unwrap();
        std::fs::write(folder.join("sub dir").join("b.rs"), "x").unwrap();
        folder
    }

    fn file(path: PathBuf, line: Option<u32>) -> LinkTarget {
        LinkTarget::File { path, line }
    }

    #[core::prelude::v1::test]
    fn relative_path() {
        let cwd = scratch_folder();
        assert_eq!(resolve_link("a.md", &cwd), file(cwd.join("a.md"), None));
    }

    #[core::prelude::v1::test]
    fn absolute_path() {
        let cwd = scratch_folder();
        let absolute = cwd.join("a.md");
        assert_eq!(resolve_link(absolute.to_str().unwrap(), Path::new("elsewhere")), file(absolute, None));
    }

    #[core::prelude::v1::test]
    fn file_scheme() {
        let cwd = scratch_folder();
        let absolute = cwd.join("a.md");
        let url = format!("file:///{}", absolute.to_str().unwrap().replace('\\', "/"));
        let LinkTarget::File { path, .. } = resolve_link(&url, Path::new("elsewhere")) else { panic!("not a file: {url}") };
        assert!(path.is_file());
    }

    #[core::prelude::v1::test]
    fn percent_encoded_space() {
        let cwd = scratch_folder();
        assert_eq!(resolve_link("sub%20dir/b.rs", &cwd), file(cwd.join("sub dir/b.rs"), None));
    }

    #[core::prelude::v1::test]
    fn line_suffix() {
        let cwd = scratch_folder();
        assert_eq!(resolve_link("a.md:12", &cwd), file(cwd.join("a.md"), Some(12)));
        assert_eq!(resolve_link("a.md:12:5", &cwd), file(cwd.join("a.md"), Some(12)));
    }

    #[core::prelude::v1::test]
    fn line_anchor() {
        let cwd = scratch_folder();
        assert_eq!(resolve_link("a.md#L7", &cwd), file(cwd.join("a.md"), Some(7)));
        assert_eq!(resolve_link("a.md#L7-L9", &cwd), file(cwd.join("a.md"), Some(7)));
    }

    #[core::prelude::v1::test]
    fn web_links_pass_through() {
        let cwd = scratch_folder();
        assert_eq!(resolve_link("https://example.com/a.md", &cwd), LinkTarget::External("https://example.com/a.md".into()));
    }

    #[core::prelude::v1::test]
    fn folder_and_missing() {
        let cwd = scratch_folder();
        assert_eq!(resolve_link("sub dir", &cwd), LinkTarget::Folder(cwd.join("sub dir")));
        assert_eq!(resolve_link("nope.txt", &cwd), LinkTarget::Missing("nope.txt".into()));
        assert_eq!(resolve_link("#heading", &cwd), LinkTarget::Ignore);
    }
}
