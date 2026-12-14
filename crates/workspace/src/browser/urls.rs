//! Address bar text to a url, and local dev-server urls found in terminal output.

const LOCAL_PREFIXES: [&str; 4] = ["http://localhost:", "https://localhost:", "http://127.0.0.1:", "http://0.0.0.0:"];

/// "localhost:3000" becomes "http://localhost:3000"; text with a dot becomes https.
pub(crate) fn normalize_address(text: &str) -> String {
    let text = text.trim().trim_matches('"');
    if let Some(file_url) = local_file_url(text) {
        return file_url;
    }
    if text.contains("://") || text.starts_with("about:") || text.starts_with("file:") || text.starts_with("data:") {
        return text.to_string();
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or_default();
    let host_name = host.split(':').next().unwrap_or_default();
    let is_local = matches!(host_name, "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]") || (host.contains(':') && !host_name.contains('.'));
    if is_local {
        return format!("http://{text}");
    }
    if !host.contains('.') || text.contains(' ') {
        return search_url(text);
    }
    format!("https://{text}")
}

/// "F:\site\a b.html" or "/f/site/x.html" becomes "file:///F:/site/a%20b.html".
fn local_file_url(text: &str) -> Option<String> {
    let path = drive_path_from_mangled_url(text).unwrap_or_else(|| text.replace('\\', "/"));
    let bytes = path.as_bytes();
    let is_drive_path = bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    if !is_drive_path {
        return None;
    }
    let encoded: String = path.chars().map(|character| match character {
        ' ' => "%20".to_string(),
        '#' => "%23".to_string(),
        '%' => "%25".to_string(),
        other => other.to_string(),
    }).collect();
    Some(format!("file:///{encoded}"))
}

/// Older builds saved "F:\a\b.html" as "http://f/a/b.html"; read it back as "F:/a/b.html".
fn drive_path_from_mangled_url(text: &str) -> Option<String> {
    let rest = text.strip_prefix("http://")?;
    let (host, path) = rest.split_once('/')?;
    let drive = host.chars().next().filter(|letter| host.len() == 1 && letter.is_ascii_alphabetic())?;
    Some(format!("{}:/{path}", drive.to_ascii_uppercase()))
}

fn search_url(text: &str) -> String {
    let query: String = text.bytes().map(|byte| match byte {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
        b' ' => "+".to_string(),
        other => format!("%{other:02X}"),
    }).collect();
    format!("https://www.google.com/search?q={query}")
}

/// Every local server url in `text`, in order of appearance, without trailing punctuation.
pub(crate) fn local_urls_in(text: &str) -> Vec<String> {
    let mut found: Vec<(usize, String)> = Vec::new();
    for prefix in LOCAL_PREFIXES {
        for (start, _) in text.match_indices(prefix) {
            let tail = &text[start + prefix.len()..];
            let port_length = tail.chars().take_while(char::is_ascii_digit).count();
            if port_length == 0 {
                continue;
            }
            let rest = &tail[port_length..];
            let path_length = if rest.starts_with('/') { rest.find(|character: char| character.is_whitespace() || character.is_control() || "\"'<>)]".contains(character)).unwrap_or(rest.len()) } else { 0 };
            let url = format!("{}{}{}", prefix, &tail[..port_length], &rest[..path_length]);
            found.push((start, url.replace("0.0.0.0", "localhost").trim_end_matches(['.', ',', ';']).to_string()));
        }
    }
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, url)| url).collect()
}

/// "localhost:3000" for the notice.
pub(crate) fn short_host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).trim_end_matches('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_local_addresses_get_http() {
        assert_eq!(normalize_address("localhost:3000"), "http://localhost:3000");
        assert_eq!(normalize_address("127.0.0.1:8080/a"), "http://127.0.0.1:8080/a");
        assert_eq!(normalize_address("example.com"), "https://example.com");
        assert_eq!(normalize_address("https://a.dev"), "https://a.dev");
        assert_eq!(normalize_address("youtube"), "https://www.google.com/search?q=youtube");
        assert_eq!(normalize_address("rust books"), "https://www.google.com/search?q=rust+books");
        assert_eq!(normalize_address("localhost:3000"), "http://localhost:3000");
    }

    #[test]
    fn local_paths_become_file_urls() {
        assert_eq!(normalize_address(r"F:\Apache\site\a b.html"), "file:///F:/Apache/site/a%20b.html");
        assert_eq!(normalize_address("\"F:/x/y.html\""), "file:///F:/x/y.html");
        assert_eq!(normalize_address("http://f/x/y.html"), "file:///F:/x/y.html");
    }

    #[test]
    fn finds_server_urls() {
        let text = "  Local:   http://localhost:5173/\n  Network: http://0.0.0.0:5173/app, ready";
        assert_eq!(local_urls_in(text), vec!["http://localhost:5173/", "http://localhost:5173/app"]);
        assert!(local_urls_in("http://localhost: nothing").is_empty());
    }
}
