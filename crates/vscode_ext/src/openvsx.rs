//! Open VSX (open-vsx.org), the open registry of VS Code extensions.

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::http::get_bytes;

const API: &str = "https://open-vsx.org/api";

/// One extension as the registry lists it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    /// `publisher.name`.
    pub id: String,
    pub namespace: String,
    pub name: String,
    pub display_name: String,
    pub description: String,
    pub version: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    /// The publisher's identity is checked by Open VSX.
    pub verified: bool,
    pub rating: Option<f64>,
}

/// One page of search results. An empty query lists the most downloaded extensions.
pub fn search(query: &str, offset: usize, size: usize) -> Result<Vec<Listing>> {
    let (offset, size) = (offset.to_string(), size.to_string());
    let sort = if query.trim().is_empty() { "downloadCount" } else { "relevance" };
    let bytes = get_bytes(&format!("{API}/-/search"), &[("query", query.trim()), ("offset", &offset), ("size", &size), ("sortBy", sort), ("sortOrder", "desc")])?;
    parse_search(&serde_json::from_slice(&bytes).context("Open VSX sent something that is not JSON")?)
}

/// The newest version of an extension, with the address of its VSIX. Extensions built per platform (Claude Code,
/// rust-analyzer, ...) come in this machine's build; the plain address can answer any platform's build.
pub fn latest(id: &str) -> Result<(Listing, String)> {
    let (namespace, name) = split_id(id)?;
    if let Some(target) = target_platform()
        && let Ok(bytes) = get_bytes(&format!("{API}/{namespace}/{name}/{target}"), &[])
        && let Ok(answer) = serde_json::from_slice::<Value>(&bytes)
        && let Ok(found) = parse_latest(&answer)
    {
        return Ok(found);
    }
    let bytes = get_bytes(&format!("{API}/{namespace}/{name}"), &[])?;
    let answer: Value = serde_json::from_slice(&bytes).context("Open VSX sent something that is not JSON")?;
    // A platform build for another machine would install but not run.
    if let (Some(target), Some(built_for)) = (target_platform(), answer.get("targetPlatform").and_then(Value::as_str))
        && built_for != "universal"
        && built_for != target
    {
        bail!("Open VSX has no {target} build of {id} (its newest is for {built_for})");
    }
    parse_latest(&answer)
}

/// VS Code's name for this machine's platform (`win32-x64`), as Open VSX files builds under it.
pub fn target_platform() -> Option<&'static str> {
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        _ => return None,
    };
    Some(target)
}

/// `publisher` and `name` of a valid id: one dot, letters, digits, `-` and `_` only.
pub fn split_id(id: &str) -> Result<(&str, &str)> {
    let valid_part = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    match id.split_once('.') {
        Some((namespace, name)) if valid_part(namespace) && valid_part(name) => Ok((namespace, name)),
        _ => bail!("{id:?} is not a valid extension id"),
    }
}

fn parse_search(answer: &Value) -> Result<Vec<Listing>> {
    if let Some(error) = answer.get("error").and_then(Value::as_str) {
        bail!("Open VSX: {error}");
    }
    let extensions = answer.get("extensions").and_then(Value::as_array).context("Open VSX answer has no extensions list")?;
    Ok(extensions.iter().filter_map(parse_listing).collect())
}

fn parse_latest(answer: &Value) -> Result<(Listing, String)> {
    if let Some(error) = answer.get("error").and_then(Value::as_str) {
        bail!("Open VSX: {error}");
    }
    let listing = parse_listing(answer).context("Open VSX answer has no extension")?;
    let download = answer.pointer("/files/download").and_then(Value::as_str).context("Open VSX lists no download for this extension")?;
    if !download.starts_with("https://") {
        bail!("Open VSX gave a download address that is not https");
    }
    Ok((listing, download.to_string()))
}

fn parse_listing(value: &Value) -> Option<Listing> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let (namespace, name) = (text("namespace"), text("name"));
    let id = format!("{namespace}.{name}");
    split_id(&id).ok()?;
    let display_name = Some(text("displayName")).filter(|display| !display.is_empty()).unwrap_or_else(|| name.clone());
    Some(Listing {
        id,
        namespace,
        name,
        display_name,
        description: text("description"),
        version: text("version"),
        downloads: value.get("downloadCount").and_then(Value::as_u64).unwrap_or(0),
        icon_url: value.pointer("/files/icon").and_then(Value::as_str).map(str::to_string),
        verified: value.get("verified").and_then(Value::as_bool).unwrap_or(false),
        rating: value.get("averageRating").and_then(Value::as_f64),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_search_results_and_skips_bad_entries() {
        let answer = json!({"offset": 0, "totalSize": 2, "extensions": [
            {"namespace": "dracula-theme", "name": "theme-dracula", "version": "2.25.1", "displayName": "Dracula Theme", "description": "Dark theme", "downloadCount": 1500, "files": {"icon": "https://open-vsx.org/icon.png"}},
            {"namespace": "bad/one", "name": "x"}
        ]});
        let listings = parse_search(&answer).unwrap();
        assert_eq!(listings.len(), 1);
        assert_eq!(listings[0].id, "dracula-theme.theme-dracula");
        assert_eq!(listings[0].display_name, "Dracula Theme");
        assert_eq!(listings[0].downloads, 1500);
        assert_eq!(listings[0].icon_url.as_deref(), Some("https://open-vsx.org/icon.png"));
    }

    #[test]
    fn parses_latest_with_download() {
        let answer = json!({"namespace": "nim-lang", "name": "nimlang", "version": "1.4.0", "files": {"download": "https://open-vsx.org/api/nim-lang/nimlang/1.4.0/file/x.vsix"}});
        let (listing, download) = parse_latest(&answer).unwrap();
        assert_eq!(listing.display_name, "nimlang");
        assert!(download.ends_with(".vsix"));
        assert!(parse_latest(&json!({"error": "Extension not found"})).is_err());
        assert!(parse_latest(&json!({"namespace": "a", "name": "b", "files": {"download": "http://x"}})).is_err());
    }

    #[test]
    fn validates_ids() {
        assert!(split_id("a-b.c_d").is_ok());
        for bad in ["", "a", "a.b.c", "../x.y", "a.b/c", "a .b", ".b"] {
            assert!(split_id(bad).is_err(), "{bad} accepted");
        }
    }
}
