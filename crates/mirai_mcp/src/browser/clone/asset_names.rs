//! File names for saved assets: a short hash of the address keeps two files with the same name apart.

const MAX_STEM_LENGTH: usize = 40;

fn address_hash(address: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in address.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

fn last_segment(address: &str) -> &str {
    let without_query = address.split(['?', '#']).next().unwrap_or_default();
    without_query.rsplit('/').next().unwrap_or_default()
}

fn extension_for_content_type(content_type: &str) -> &'static str {
    let lower = content_type.to_ascii_lowercase();
    let known = [
        ("text/css", "css"),
        ("javascript", "js"),
        ("image/png", "png"),
        ("image/jpeg", "jpg"),
        ("image/gif", "gif"),
        ("image/svg", "svg"),
        ("image/webp", "webp"),
        ("image/avif", "avif"),
        ("image/x-icon", "ico"),
        ("image/vnd.microsoft.icon", "ico"),
        ("font/woff2", "woff2"),
        ("font/woff", "woff"),
        ("font/ttf", "ttf"),
        ("font/otf", "otf"),
        ("application/json", "json"),
        ("text/html", "html"),
    ];
    known.into_iter().find(|(marker, _)| lower.contains(marker)).map_or("bin", |(_, extension)| extension)
}

fn split_stem_and_extension(segment: &str) -> (&str, Option<&str>) {
    match segment.rsplit_once('.') {
        Some((stem, extension)) if !extension.is_empty() && extension.len() <= 5 && extension.chars().all(|letter| letter.is_ascii_alphanumeric()) => (stem, Some(extension)),
        _ => (segment, None),
    }
}

fn safe_stem(stem: &str) -> String {
    let cleaned: String = stem.chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '-' || letter == '_' { letter } else { '-' }).take(MAX_STEM_LENGTH).collect();
    if cleaned.is_empty() { "file".to_string() } else { cleaned }
}

pub fn local_name(address: &str, content_type: &str) -> String {
    let (stem, extension) = split_stem_and_extension(last_segment(address));
    let extension = extension.map(str::to_ascii_lowercase).unwrap_or_else(|| extension_for_content_type(content_type).to_string());
    format!("{}-{}.{extension}", address_hash(address), safe_stem(stem))
}

pub fn is_css(address: &str, content_type: &str) -> bool {
    content_type.to_ascii_lowercase().contains("text/css") || last_segment(address).to_ascii_lowercase().ends_with(".css")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn keeps_extension_and_cleans_stem() {
        let name = local_name("https://e.test/a/My Logo!.PNG?v=3", "image/png");
        assert!(name.ends_with("-My-Logo-.png"), "{name}");
    }

    #[::core::prelude::v1::test]
    fn takes_extension_from_content_type() {
        assert!(local_name("https://e.test/font", "font/woff2").ends_with("-font.woff2"));
        assert!(local_name("https://e.test/", "text/css; charset=utf-8").ends_with("-file.css"));
    }

    #[::core::prelude::v1::test]
    fn same_name_different_address_gets_different_files() {
        assert_ne!(local_name("https://a.test/x.css", ""), local_name("https://b.test/x.css", ""));
    }

    #[::core::prelude::v1::test]
    fn detects_css() {
        assert!(is_css("https://e.test/site.css?v=1", ""));
        assert!(is_css("https://e.test/style", "text/css"));
        assert!(!is_css("https://e.test/app.js", "text/javascript"));
    }
}
