//! Spots video pages, so the downloader can start with the address of the open tab.

const VIDEO_PAGE_MARKERS: [&str; 7] = ["youtube.com/watch", "youtu.be/", "instagram.com/reel", "tiktok.com/", "vimeo.com/", "/status/", "youtube.com/shorts"];

fn host_is_x(url: &str) -> bool {
    url.contains("x.com/") || url.contains("twitter.com/")
}

pub(crate) fn video_page_url(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    if !lower.starts_with("http") {
        return None;
    }
    let is_video = VIDEO_PAGE_MARKERS.iter().any(|marker| lower.contains(marker) && (*marker != "/status/" || host_is_x(&lower)));
    is_video.then(|| url.to_string())
}

pub(crate) fn looks_like_url(text: &str) -> bool {
    let text = text.trim();
    (text.starts_with("http://") || text.starts_with("https://")) && !text.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn video_pages_are_found() {
        assert!(video_page_url("https://www.youtube.com/watch?v=abc").is_some());
        assert!(video_page_url("https://youtu.be/abc").is_some());
        assert!(video_page_url("https://www.instagram.com/reel/xyz/").is_some());
        assert!(video_page_url("https://x.com/someone/status/123").is_some());
        assert!(video_page_url("https://vimeo.com/123").is_some());
    }

    #[::core::prelude::v1::test]
    fn other_pages_are_not() {
        assert!(video_page_url("https://example.com/").is_none());
        assert!(video_page_url("https://example.com/status/1").is_none());
        assert!(video_page_url("file:///C:/a.html").is_none());
    }

    #[::core::prelude::v1::test]
    fn url_check() {
        assert!(looks_like_url(" https://a.com/x "));
        assert!(!looks_like_url("hello world"));
        assert!(!looks_like_url("https://a.com/x y"));
    }
}
