//! Pure URL and CSS rewriting for `browser_save_page`: resolve a reference against its page, find `url()` and
//! `@import` references in CSS, and swap known URLs for local file paths.

use std::collections::HashMap;

const UNFETCHABLE_SCHEMES: [&str; 6] = ["data:", "javascript:", "blob:", "about:", "mailto:", "tel:"];

struct UrlParts {
    scheme: String,
    authority: String,
    path_and_query: String,
}

fn split_url(url: &str) -> Option<UrlParts> {
    let (scheme, rest) = url.split_once("://")?;
    let (authority, path_and_query) = match rest.find(['/', '?']) {
        Some(index) => rest.split_at(index),
        None => (rest, "/"),
    };
    let path_and_query = if path_and_query.starts_with('?') { format!("/{path_and_query}") } else { path_and_query.to_string() };
    Some(UrlParts { scheme: scheme.to_string(), authority: authority.to_string(), path_and_query })
}

fn normalise_path(path_and_query: &str) -> String {
    let (path, query) = match path_and_query.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (path_and_query, None),
    };
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let last_index = parts.len().saturating_sub(1);
    let mut kept: Vec<&str> = Vec::new();
    let mut trailing_slash = false;
    for (index, part) in parts.iter().enumerate() {
        let is_last = index == last_index;
        match *part {
            "." => trailing_slash = is_last,
            ".." => {
                kept.pop();
                trailing_slash = is_last;
            }
            "" if is_last => trailing_slash = true,
            other => {
                kept.push(other);
                trailing_slash = false;
            }
        }
    }
    let mut result = format!("/{}", kept.join("/"));
    if trailing_slash && !kept.is_empty() {
        result.push('/');
    }
    if let Some(query) = query {
        result.push('?');
        result.push_str(query);
    }
    result
}

fn is_absolute_http(reference: &str) -> bool {
    let lower = reference.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// The absolute http(s) address of `reference` as seen from the page at `base`, without a fragment.
/// None for data:, blob:, javascript:, other schemes and empty references.
pub fn resolve_url(base: &str, reference: &str) -> Option<String> {
    let reference = reference.trim();
    let reference = reference.split('#').next().unwrap_or_default();
    let lower = reference.to_ascii_lowercase();
    if reference.is_empty() || UNFETCHABLE_SCHEMES.iter().any(|scheme| lower.starts_with(scheme)) {
        return None;
    }
    if is_absolute_http(reference) {
        return Some(reference.to_string());
    }
    let first_segment = reference.split('/').next().unwrap_or_default();
    if first_segment.contains(':') && !reference.starts_with("//") {
        return None;
    }
    let base_parts = split_url(base.split('#').next().unwrap_or_default())?;
    let origin = format!("{}://{}", base_parts.scheme, base_parts.authority);
    if let Some(rest) = reference.strip_prefix("//") {
        return Some(format!("{}://{rest}", base_parts.scheme));
    }
    if reference.starts_with('/') {
        return Some(format!("{origin}{}", normalise_path(reference)));
    }
    let base_path = base_parts.path_and_query.split('?').next().unwrap_or("/");
    if reference.starts_with('?') {
        return Some(format!("{origin}{base_path}{reference}"));
    }
    let directory = &base_path[..=base_path.rfind('/').unwrap_or(0)];
    Some(format!("{origin}{}", normalise_path(&format!("{directory}{reference}"))))
}

pub struct CssReference {
    pub start: usize,
    pub end: usize,
    pub reference: String,
    pub is_import_string: bool,
}

fn skip_spaces(text: &str, mut index: usize) -> usize {
    let bytes = text.as_bytes();
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

/// Reads a quoted string starting at `quote_index`; returns (inner text, index after the closing quote).
fn read_quoted(text: &str, quote_index: usize) -> Option<(String, usize)> {
    let quote = text.as_bytes()[quote_index] as char;
    let inner_start = quote_index + 1;
    let length = text[inner_start..].find(quote)?;
    Some((text[inner_start..inner_start + length].to_string(), inner_start + length + 1))
}

fn read_url_function(css: &str, url_index: usize) -> Option<CssReference> {
    let inner_start = skip_spaces(css, url_index + 4);
    let bracket = css.as_bytes().get(inner_start).copied()?;
    if bracket == b'"' || bracket == b'\'' {
        let (reference, after_quote) = read_quoted(css, inner_start)?;
        let close = css[after_quote..].find(')')? + after_quote;
        return Some(CssReference { start: url_index, end: close + 1, reference, is_import_string: false });
    }
    let close = css[inner_start..].find(')')? + inner_start;
    Some(CssReference { start: url_index, end: close + 1, reference: css[inner_start..close].trim().to_string(), is_import_string: false })
}

fn read_import_string(css: &str, import_index: usize) -> Option<CssReference> {
    let quote_index = skip_spaces(css, import_index + "@import".len());
    let quote = css.as_bytes().get(quote_index).copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let (reference, end) = read_quoted(css, quote_index)?;
    Some(CssReference { start: quote_index, end, reference, is_import_string: true })
}

pub fn css_references(css: &str) -> Vec<CssReference> {
    let lowered = css.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut cursor = 0;
    while cursor < css.len() {
        let next_url = lowered[cursor..].find("url(").map(|offset| cursor + offset);
        let next_import = lowered[cursor..].find("@import").map(|offset| cursor + offset);
        let (index, is_import) = match (next_url, next_import) {
            (None, None) => break,
            (Some(url_index), None) => (url_index, false),
            (None, Some(import_index)) => (import_index, true),
            (Some(url_index), Some(import_index)) if import_index < url_index => (import_index, true),
            (Some(url_index), Some(_)) => (url_index, false),
        };
        let reference = if is_import { read_import_string(css, index) } else { read_url_function(css, index) };
        cursor = match reference {
            Some(reference) => {
                let end = reference.end;
                found.push(reference);
                end
            }
            None => index + if is_import { "@import".len() } else { 4 },
        };
    }
    found
}

/// CSS with every reference whose absolute address is in `local_names` pointed at `prefix + local name`.
pub fn rewrite_css(css: &str, base_url: &str, local_names: &HashMap<String, String>, prefix: &str) -> String {
    let mut output = String::with_capacity(css.len());
    let mut cursor = 0;
    for reference in css_references(css) {
        let Some(absolute) = resolve_url(base_url, &reference.reference) else { continue };
        let Some(name) = local_names.get(&absolute) else { continue };
        output.push_str(&css[cursor..reference.start]);
        let path = format!("{prefix}{name}");
        if reference.is_import_string {
            output.push_str(&format!("\"{path}\""));
        } else {
            output.push_str(&format!("url(\"{path}\")"));
        }
        cursor = reference.end;
    }
    output.push_str(&css[cursor..]);
    output
}

/// HTML with every known absolute address (plain and with `&amp;`) swapped for `prefix + local name`.
pub fn rewrite_html(html: &str, local_names: &HashMap<String, String>, prefix: &str) -> String {
    let mut addresses: Vec<&String> = local_names.keys().collect();
    addresses.sort_by_key(|address| std::cmp::Reverse(address.len()));
    let mut output = html.to_string();
    for address in addresses {
        let path = format!("{prefix}{}", local_names[address]);
        output = output.replace(&address.replace('&', "&amp;"), &path);
        output = output.replace(address.as_str(), &path);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://example.com/blog/post/index.html?x=1";

    #[::core::prelude::v1::test]
    fn resolves_relative_references() {
        assert_eq!(resolve_url(BASE, "style.css").as_deref(), Some("https://example.com/blog/post/style.css"));
        assert_eq!(resolve_url(BASE, "../img/a.png").as_deref(), Some("https://example.com/blog/img/a.png"));
        assert_eq!(resolve_url(BASE, "/fonts/f.woff2").as_deref(), Some("https://example.com/fonts/f.woff2"));
        assert_eq!(resolve_url(BASE, "//cdn.test/x.js").as_deref(), Some("https://cdn.test/x.js"));
        assert_eq!(resolve_url(BASE, "?page=2").as_deref(), Some("https://example.com/blog/post/index.html?page=2"));
    }

    #[::core::prelude::v1::test]
    fn drops_fragments_and_unfetchable_references() {
        assert_eq!(resolve_url(BASE, "https://a.test/x.css#top").as_deref(), Some("https://a.test/x.css"));
        assert_eq!(resolve_url(BASE, "data:image/png;base64,AAAA"), None);
        assert_eq!(resolve_url(BASE, "#section"), None);
        assert_eq!(resolve_url(BASE, "javascript:void(0)"), None);
        assert_eq!(resolve_url(BASE, ""), None);
    }

    #[::core::prelude::v1::test]
    fn finds_url_and_import_references() {
        let css = "@import \"theme.css\"; a{background:url( 'a.png' )} b{src:url(f.woff2) format(\"woff2\")} c{x:url(data:image/gif;base64,R0lG)}";
        let references: Vec<String> = css_references(css).into_iter().map(|reference| reference.reference).collect();
        assert_eq!(references, vec!["theme.css", "a.png", "f.woff2", "data:image/gif;base64,R0lG"]);
    }

    #[::core::prelude::v1::test]
    fn rewrites_known_css_references_only() {
        let mut names = HashMap::new();
        names.insert("https://example.com/css/a.png".to_string(), "1-a.png".to_string());
        let css = "a{background:url(a.png)} b{background:url(missing.png)} @import \"https://example.com/css/a.png\";";
        let rewritten = rewrite_css(css, "https://example.com/css/site.css", &names, "");
        assert_eq!(rewritten, "a{background:url(\"1-a.png\")} b{background:url(missing.png)} @import \"1-a.png\";");
    }

    #[::core::prelude::v1::test]
    fn rewrites_html_with_escaped_ampersands() {
        let mut names = HashMap::new();
        names.insert("https://e.test/a.js?x=1&y=2".to_string(), "h-a.js".to_string());
        names.insert("https://e.test/a.js".to_string(), "h2-a.js".to_string());
        let html = "<script src=\"https://e.test/a.js?x=1&amp;y=2\"></script><script src=\"https://e.test/a.js\"></script>";
        let rewritten = rewrite_html(html, &names, "assets/");
        assert_eq!(rewritten, "<script src=\"assets/h-a.js\"></script><script src=\"assets/h2-a.js\"></script>");
    }
}
