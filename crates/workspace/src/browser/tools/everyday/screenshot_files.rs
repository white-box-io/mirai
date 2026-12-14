//! Where full-page screenshots (and saved QR codes) go and what they are called.

use std::path::PathBuf;

use chrono::NaiveDateTime;

const LARGEST_SIDE: u32 = 16000;

/// Downloads/Mirai in the user's profile.
pub(in crate::browser::tools) fn screenshot_folder() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    Some(PathBuf::from(profile).join("Downloads").join("Mirai"))
}

/// The size to capture: at least 1 pixel, at most 16000 (the browser's picture limit).
pub(super) fn capped_size(width: u32, height: u32) -> (u32, u32) {
    (width.clamp(1, LARGEST_SIDE), height.clamp(1, LARGEST_SIDE))
}

pub(in crate::browser::tools) fn site_name(url: &str) -> String {
    let host = url.split("//").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or("page");
    let cleaned: String = host.chars().map(|character| if character.is_ascii_alphanumeric() || character == '.' || character == '-' { character } else { '-' }).collect();
    if cleaned.is_empty() { "page".to_string() } else { cleaned }
}

pub(super) fn screenshot_file_name(url: &str, now: NaiveDateTime) -> String {
    format!("{}-{}.png", site_name(url), now.format("%Y%m%d-%H%M%S"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[::core::prelude::v1::test]
    fn file_name_has_site_and_time() {
        let now = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap().and_hms_opt(9, 5, 7).unwrap();
        assert_eq!(screenshot_file_name("https://docs.example.com:8080/a?b=1", now), "docs.example.com-8080-20261213-090507.png");
        assert_eq!(screenshot_file_name("", now), "page-20261213-090507.png");
    }

    #[::core::prelude::v1::test]
    fn sizes_are_capped() {
        assert_eq!(capped_size(0, 20000), (1, 16000));
        assert_eq!(capped_size(800, 600), (800, 600));
    }
}
