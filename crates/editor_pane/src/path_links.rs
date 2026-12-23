//! Ctrl+click on a file path written in the code opens that file, like VS Code's document links:
//! `require 'inc/db.php'`, `include __DIR__ . '/header.php'`, `src="js/app.js"`, `href="css/site.css"`,
//! `url(../img/logo.png)`, `import x from './util.js'`. The path is looked for beside the file, then from the
//! project root. Web addresses and data URLs are left alone.

use std::ops::Range;
use std::path::{Path, PathBuf};

/// The quoted (or `url(...)`) text the offset is in, when it reads like a path.
pub(crate) fn path_at(text: &str, offset: usize) -> Option<(String, Range<usize>)> {
    let offset = offset.min(text.len());
    let line_start = text[..offset].rfind('\n').map(|at| at + 1).unwrap_or(0);
    let line_end = text[offset..].find('\n').map(|at| offset + at).unwrap_or(text.len());
    let line = &text[line_start..line_end];
    let at = offset - line_start;
    let (start, end) = quoted_span(line, at).or_else(|| url_span(line, at))?;
    let raw = line[start..end].trim();
    let path = raw.split(['?', '#']).next().unwrap_or(raw);
    let looks_like_path = !path.is_empty()
        && !path.contains("://")
        && !path.starts_with("//")
        && !path.starts_with("data:")
        && !path.starts_with("mailto:")
        && !path.contains(['<', '>', '{', '}', '$', '\t'])
        && (path.contains('/') || path.contains('\\') || path.contains('.'));
    looks_like_path.then(|| (path.to_string(), line_start + start..line_start + end))
}

/// Between the quotes around `at` on one line.
fn quoted_span(line: &str, at: usize) -> Option<(usize, usize)> {
    let before = &line[..at.min(line.len())];
    let (open, quote) = before.char_indices().rev().find(|(_, c)| matches!(c, '"' | '\'' | '`'))?;
    // An even number of that quote before the opener means the opener really opens a string.
    if before[..open].matches(quote).count() % 2 == 1 {
        return None;
    }
    let close = line[open + 1..].find(quote).map(|at| open + 1 + at)?;
    (close >= at).then_some((open + 1, close))
}

/// Inside CSS `url(...)` without quotes.
fn url_span(line: &str, at: usize) -> Option<(usize, usize)> {
    let open = line[..at.min(line.len())].rfind("url(")? + 4;
    let close = line[open..].find(')').map(|end| open + end)?;
    (close >= at).then_some((open, close))
}

/// The file a written path names: beside the file first, then from the project root (a leading `/` is the root).
pub(crate) fn resolve(written: &str, file: &Path, project_root: &Path) -> Option<PathBuf> {
    let relative = written.trim_start_matches("./");
    let rooted = written.trim_start_matches(['/', '\\']);
    let folder = file.parent()?;
    let candidates = [folder.join(relative), folder.join(rooted), project_root.join(rooted)];
    candidates.into_iter().find(|candidate| candidate.is_file()).map(|found| normalize(&found))
}

/// `a/b/../c` becomes `a/c`, so the tab shows a clean path.
fn normalize(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                clean.pop();
            }
            std::path::Component::CurDir => {}
            other => clean.push(other.as_os_str()),
        }
    }
    clean
}

/// A definition link to the top of the file, for the editor's Ctrl+click.
pub(crate) fn link_for(text: &str, offset: usize, file: &Path, project_root: &Path) -> Option<lsp_types::LocationLink> {
    let (written, span) = path_at(text, offset)?;
    let target = resolve(&written, file, project_root)?;
    let uri = lsp_client::path_to_uri(&target).parse().ok()?;
    let start = crate::text_edits::offset_to_position(text, span.start);
    let end = crate::text_edits::offset_to_position(text, span.end);
    let top = lsp_types::Range::default();
    Some(lsp_types::LocationLink { origin_selection_range: Some(lsp_types::Range::new(start, end)), target_uri: uri, target_range: top, target_selection_range: top })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn paths_in_strings_and_urls() {
        let text = "<?php require __DIR__ . '/inc/db.php'; ?>\n<link href=\"css/site.css?v=2\">\n.a { background: url(../img/x.png) }\n<a href=\"https://x.com/a.js\">";
        let at = |needle: &str| text.find(needle).unwrap() + 2;
        assert_eq!(path_at(text, at("inc/db")).unwrap().0, "/inc/db.php");
        assert_eq!(path_at(text, at("site.css")).unwrap().0, "css/site.css");
        assert_eq!(path_at(text, at("img/x")).unwrap().0, "../img/x.png");
        assert!(path_at(text, at("x.com")).is_none());
        assert!(path_at("echo 'hello world';", 8).is_none());
    }

    #[::core::prelude::v1::test]
    fn resolves_beside_the_file_then_from_the_root() {
        let root = std::env::temp_dir().join(format!("mirai-path-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("inc")).unwrap();
        std::fs::write(root.join("inc/db.php"), "").unwrap();
        std::fs::write(root.join("pages/side.php"), "").unwrap();
        let file = root.join("pages/index.php");
        assert_eq!(resolve("side.php", &file, &root), Some(normalize(&root.join("pages/side.php"))));
        assert_eq!(resolve("/inc/db.php", &file, &root), Some(normalize(&root.join("inc/db.php"))));
        assert_eq!(resolve("../inc/db.php", &file, &root), Some(normalize(&root.join("inc/db.php"))));
        assert_eq!(resolve("missing.php", &file, &root), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
