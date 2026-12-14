//! Pure helpers for `browser_crawl`: which links to follow and what to call a page's folder.

const FILE_EXTENSIONS_NOT_PAGES: [&str; 24] = [
    "pdf", "zip", "gz", "rar", "7z", "png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "ico", "mp4", "webm", "mp3", "css", "js", "json", "xml", "woff", "woff2", "ttf", "exe",
];
const MAX_SLUG_LENGTH: usize = 60;

/// The address without its fragment; None when it is not http(s).
pub fn page_key(url: &str) -> Option<String> {
    let without_fragment = url.split('#').next().unwrap_or_default().trim();
    let lower = without_fragment.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")).then(|| without_fragment.to_string())
}

/// `scheme://host[:port]`, lowercase.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (!authority.is_empty()).then(|| format!("{scheme}://{authority}").to_ascii_lowercase())
}

fn looks_like_file(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let last_segment = path.rsplit('/').next().unwrap_or_default();
    match last_segment.rsplit_once('.') {
        Some((_, extension)) => FILE_EXTENSIONS_NOT_PAGES.contains(&extension.to_ascii_lowercase().as_str()),
        None => false,
    }
}

pub fn should_visit(url: &str, origin: &str, same_origin_only: bool) -> bool {
    if looks_like_file(url) {
        return false;
    }
    !same_origin_only || origin_of(url).is_some_and(|link_origin| link_origin == origin)
}

pub fn page_slug(url: &str) -> String {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let slug: String = without_scheme.chars().map(|letter| if letter.is_ascii_alphanumeric() { letter.to_ascii_lowercase() } else { '-' }).collect();
    let trimmed = slug.trim_matches('-');
    let shortened: String = trimmed.chars().take(MAX_SLUG_LENGTH).collect();
    if shortened.is_empty() { "page".to_string() } else { shortened }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn page_key_drops_fragment_and_rejects_other_schemes() {
        assert_eq!(page_key("https://a.test/x#top").as_deref(), Some("https://a.test/x"));
        assert_eq!(page_key("mailto:a@b.test"), None);
    }

    #[::core::prelude::v1::test]
    fn follows_same_origin_pages_only() {
        let origin = origin_of("https://A.test/start").unwrap_or_default();
        assert_eq!(origin, "https://a.test");
        assert!(should_visit("https://a.test/about?x=1", &origin, true));
        assert!(!should_visit("https://b.test/about", &origin, true));
        assert!(should_visit("https://b.test/about", &origin, false));
        assert!(!should_visit("https://a.test/files/report.PDF", &origin, true));
    }

    #[::core::prelude::v1::test]
    fn slug_is_short_and_safe() {
        assert_eq!(page_slug("https://a.test/blog/post-1?x=2"), "a-test-blog-post-1-x-2");
        assert_eq!(page_slug("https://"), "page");
        assert!(page_slug(&format!("https://a.test/{}", "x".repeat(200))).len() <= 60);
    }
}
