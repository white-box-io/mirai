//! What the Extensions page shows about one extension, as VS Code's extension editor does: the marketplace facts
//! (Open VSX), its README and changelog, its icon (cached on disk), and, for an installed one, its size.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::Value;

use crate::http::get_bytes;
use crate::openvsx::{split_id, target_platform};

const API: &str = "https://open-vsx.org/api";

#[derive(Debug, Clone, Default)]
pub struct Details {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub version: String,
    pub publisher: String,
    pub verified: bool,
    pub downloads: u64,
    pub rating: Option<f64>,
    pub reviews: u64,
    /// ISO date of the newest release.
    pub released: String,
    pub categories: Vec<String>,
    pub license: String,
    pub repository: Option<String>,
    pub homepage: Option<String>,
    pub bugs: Option<String>,
    pub readme_url: Option<String>,
    pub changelog_url: Option<String>,
    pub icon_url: Option<String>,
    /// The extension's package.json on the marketplace.
    pub manifest_url: Option<String>,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn link(value: &Value, key: &str) -> Option<String> {
    Some(text(value, key)).filter(|url| url.starts_with("https://") || url.starts_with("http://"))
}

/// The marketplace page of `id` on Open VSX (this machine's build when there is one).
pub fn details(id: &str) -> Result<Details> {
    let (namespace, name) = split_id(id)?;
    let platform = target_platform().and_then(|target| get_bytes(&format!("{API}/{namespace}/{name}/{target}"), &[]).ok());
    let bytes = match platform {
        Some(bytes) => bytes,
        None => get_bytes(&format!("{API}/{namespace}/{name}"), &[])?,
    };
    let answer: Value = serde_json::from_slice(&bytes).context("Open VSX sent something that is not JSON")?;
    Ok(parse_details(&answer))
}

fn parse_details(answer: &Value) -> Details {
    let files = &answer["files"];
    let display_name = Some(text(answer, "displayName")).filter(|name| !name.is_empty()).unwrap_or_else(|| text(answer, "name"));
    // The namespace's display name ("Anthropic") is the publisher VS Code shows; who uploaded it comes after.
    let publisher = [&answer["namespaceDisplayName"], &answer["publishedBy"]["fullName"], &answer["publishedBy"]["loginName"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|name| !name.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| text(answer, "namespace"));
    Details {
        id: format!("{}.{}", text(answer, "namespace"), text(answer, "name")),
        display_name,
        description: text(answer, "description"),
        version: text(answer, "version"),
        publisher,
        verified: answer["verified"] == true,
        downloads: answer["downloadCount"].as_u64().unwrap_or(0),
        rating: answer["averageRating"].as_f64(),
        reviews: answer["reviewCount"].as_u64().unwrap_or(0),
        released: text(answer, "timestamp"),
        categories: answer["categories"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
        license: text(answer, "license"),
        repository: link(answer, "repository"),
        homepage: link(answer, "homepage"),
        bugs: link(answer, "bugs"),
        readme_url: link(files, "readme"),
        changelog_url: link(files, "changelog"),
        icon_url: link(files, "icon"),
        manifest_url: link(files, "manifest"),
    }
}

/// A text file from the marketplace (README, changelog).
pub fn fetch_text(url: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&get_bytes(url, &[])?).into_owned())
}

/// The README of an installed extension, from its folder.
pub fn local_readme(folder: &Path) -> Option<String> {
    let entries = std::fs::read_dir(folder).ok()?;
    let file = entries.flatten().map(|entry| entry.path()).find(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.eq_ignore_ascii_case("readme.md")))?;
    std::fs::read_to_string(file).ok()
}

/// The CHANGELOG of an installed extension, from its folder.
pub fn local_changelog(folder: &Path) -> Option<String> {
    let entries = std::fs::read_dir(folder).ok()?;
    let file = entries.flatten().map(|entry| entry.path()).find(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.eq_ignore_ascii_case("changelog.md")))?;
    std::fs::read_to_string(file).ok()
}

/// Where icons are cached: `~/.mirai/cache/extension-icons`.
fn icon_cache() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("cache").join("extension-icons"))
}

/// The icon of `id` on disk, downloading it once from `url`. `None` when it cannot be had.
pub fn cached_icon(id: &str, url: &str) -> Option<PathBuf> {
    split_id(id).ok()?;
    let extension = url.rsplit('.').next().filter(|ext| ["png", "jpg", "jpeg", "svg", "gif", "webp"].contains(&ext.to_ascii_lowercase().as_str())).unwrap_or("png").to_ascii_lowercase();
    let folder = icon_cache()?;
    let file = folder.join(format!("{}.{extension}", id.to_lowercase()));
    if file.is_file() {
        return Some(file);
    }
    let bytes = get_bytes(url, &[]).ok()?;
    std::fs::create_dir_all(&folder).ok()?;
    std::fs::write(&file, bytes).ok()?;
    Some(file)
}

/// The size of a folder and everything in it, in bytes.
pub fn folder_size(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => folder_size(&entry.path()),
            Ok(_) => entry.metadata().map(|metadata| metadata.len()).unwrap_or(0),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn details_read_the_marketplace_answer() {
        let answer = json!({
            "namespace": "Anthropic", "name": "claude-code", "displayName": "Claude Code for VS Code", "version": "2.1.353",
            "verified": true, "downloadCount": 32693669, "averageRating": 3.6, "reviewCount": 894, "timestamp": "2026-12-18T10:00:00Z",
            "categories": ["AI", "Chat"], "publishedBy": { "loginName": "anthropic", "fullName": "Anthropic" }, "repository": "https://github.com/anthropics/claude-code",
            "files": { "readme": "https://open-vsx.org/readme", "icon": "https://open-vsx.org/icon.png" }
        });
        let details = parse_details(&answer);
        assert_eq!(details.id, "Anthropic.claude-code");
        assert_eq!(details.publisher, "Anthropic");
        assert!(details.verified);
        assert_eq!(details.categories, vec!["AI", "Chat"]);
        assert_eq!(details.readme_url.as_deref(), Some("https://open-vsx.org/readme"));
        assert_eq!(details.changelog_url, None);
    }
}
