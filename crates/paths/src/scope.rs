//! Project scope of an MCP connection: the folder rides in the url as `?project=<encoded folder>`.

pub const QUERY_KEY: &str = "project";

/// Lower case, backslashes, no trailing separator: `F:/Work/App/` -> `f:\work\app`.
pub fn normalize(path: &str) -> String {
    path.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// True when `path` is `folder` or inside it. Whole folder names only: `app-two` is not inside `app`.
pub fn is_inside(path: &str, folder: &str) -> bool {
    let folder = normalize(folder);
    if folder.is_empty() {
        return false;
    }
    let path = normalize(path);
    path == folder || path.starts_with(&format!("{folder}\\"))
}

pub fn encode_component(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => encoded.push(byte as char),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

pub fn decode_component(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex_pair = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok()).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex_pair) {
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

/// The calling Mirai thread rides in the url as `?thread=<id>`, so mirai-mcp knows who asks.
pub const THREAD_KEY: &str = "thread";

fn query_value(request_path: &str, key: &str) -> Option<String> {
    let (_, query) = request_path.split_once('?')?;
    let value = query.split('&').find_map(|pair| {
        let (pair_key, value) = pair.split_once('=')?;
        (pair_key == key).then_some(value)
    })?;
    let decoded = decode_component(value);
    (!decoded.trim().is_empty()).then_some(decoded)
}

/// The folder in `/mcp?project=...`, or None when there is no (or an empty) project parameter.
pub fn from_request_path(request_path: &str) -> Option<String> {
    query_value(request_path, QUERY_KEY)
}

static THREAD_ALIASES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, String>>> = std::sync::LazyLock::new(Default::default);

/// A spare session is made before its thread exists and carries a placeholder id; on handover the placeholder becomes this thread.
pub fn alias_thread(placeholder: &str, thread_id: &str) {
    if let Ok(mut aliases) = THREAD_ALIASES.lock() {
        aliases.insert(placeholder.to_string(), thread_id.to_string());
    }
}

/// The calling thread in `/mcp?thread=...`, or None (a session that carries no thread id).
pub fn thread_from_request_path(request_path: &str) -> Option<String> {
    let thread = query_value(request_path, THREAD_KEY)?;
    let aliased = THREAD_ALIASES.lock().ok().and_then(|aliases| aliases.get(&thread).cloned());
    Some(aliased.unwrap_or(thread))
}

/// The main mirai-mcp url, scoped to a project folder when one is given.
pub fn mcp_url(folder: Option<&str>) -> String {
    mcp_url_for(folder, None)
}

/// The main mirai-mcp url, scoped to a project folder and the calling thread when given.
pub fn mcp_url_for(folder: Option<&str>, thread_id: Option<&str>) -> String {
    let base = format!("http://127.0.0.1:{}/mcp", crate::mcp_port());
    let mut pairs = Vec::new();
    if let Some(folder) = folder.filter(|folder| !folder.trim().is_empty()) {
        pairs.push(format!("{QUERY_KEY}={}", encode_component(folder)));
    }
    if let Some(thread_id) = thread_id.filter(|thread_id| !thread_id.trim().is_empty()) {
        pairs.push(format!("{THREAD_KEY}={}", encode_component(thread_id)));
    }
    if pairs.is_empty() { base } else { format!("{base}?{}", pairs.join("&")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_is_case_and_slash_blind() {
        assert!(is_inside("F:/Work/App/src/a.php", "f:\\work\\app"));
        assert!(is_inside("f:\\work\\app", "F:/Work/App/"));
        assert!(!is_inside("F:\\work\\app-two", "F:\\work\\app"));
        assert!(!is_inside("F:\\work", "F:\\work\\app"));
        assert!(!is_inside("F:\\work", ""));
    }

    #[test]
    fn folder_survives_the_url() {
        let folder = "F:\\my work\\app & más";
        let url = mcp_url(Some(folder));
        let request_path = url.split_once("10130").map(|(_, rest)| rest).unwrap_or_default();
        assert_eq!(from_request_path(request_path).as_deref(), Some(folder));
    }

    #[test]
    fn no_project_means_no_scope() {
        assert_eq!(from_request_path("/mcp"), None);
        assert_eq!(from_request_path("/mcp?project="), None);
        assert_eq!(from_request_path("/mcp?other=1&project=F%3A%5Capp").as_deref(), Some("F:\\app"));
        assert_eq!(mcp_url(None), "http://127.0.0.1:10130/mcp");
    }

    #[test]
    fn thread_rides_next_to_the_project() {
        let url = mcp_url_for(Some("F:\\app"), Some("t-12"));
        assert!(url.ends_with("?project=F%3A%5Capp&thread=t-12"));
        let request_path = url.split_once("10130").map(|(_, rest)| rest).unwrap_or_default();
        assert_eq!(thread_from_request_path(request_path).as_deref(), Some("t-12"));
        assert_eq!(from_request_path(request_path).as_deref(), Some("F:\\app"));
    }

    #[test]
    fn spare_placeholder_maps_to_the_handed_over_thread() {
        let path = mcp_url_for(Some("F:\\app"), Some("spare-test-1")).split_once("10130").map(|(_, rest)| rest.to_string()).unwrap_or_default();
        assert_eq!(thread_from_request_path(&path).as_deref(), Some("spare-test-1"));
        alias_thread("spare-test-1", "t-99");
        assert_eq!(thread_from_request_path(&path).as_deref(), Some("t-99"));
    }

    #[test]
    fn thread_alone_and_missing_thread() {
        assert!(mcp_url_for(None, Some("t-1")).ends_with("/mcp?thread=t-1"));
        assert_eq!(thread_from_request_path("/mcp?project=F%3A"), None);
        assert_eq!(thread_from_request_path("/mcp?thread="), None);
        assert_eq!(mcp_url_for(Some(" "), Some("")), "http://127.0.0.1:10130/mcp");
    }
}
