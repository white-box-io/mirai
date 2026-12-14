use anyhow::{Context, Result};
use serde::Deserialize;

const REGISTRY_URL: &str = "https://api.zed.dev/extensions?max_schema_version=1&include_native=false";

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct RegistryEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub download_count: u64,
    #[serde(default)]
    pub provides: Vec<String>,
}

#[derive(Deserialize)]
struct RegistryResponse {
    data: Vec<RegistryEntry>,
}

pub fn parse_registry(json: &str) -> Result<Vec<RegistryEntry>> {
    let response: RegistryResponse = serde_json::from_str(json).context("registry answer is not valid")?;
    Ok(response.data)
}

pub fn search_registry(query: &str) -> Result<Vec<RegistryEntry>> {
    let body = crate::http::get_bytes(REGISTRY_URL, &[("filter", query.trim())])?;
    parse_registry(&String::from_utf8_lossy(&body))
}

/// "themes, icon-themes" -> "Themes, Icon themes".
pub fn provides_label(provides: &[String]) -> String {
    let words: Vec<String> = provides.iter().map(|kind| capitalize(&kind.replace(['-', '_'], " "))).collect();
    words.join(", ")
}

fn capitalize(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

pub fn format_count(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=999_999 => format!("{:.1}K", count as f64 / 1_000.0),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"data":[{"id":"catppuccin","name":"Catppuccin","version":"0.2.27","description":"Soothing pastel theme for Zed","authors":["Catppuccin <releases@catppuccin.com>"],"repository":"https://github.com/catppuccin/zed","schema_version":1,"wasm_api_version":null,"provides":["themes"],"published_at":"2026-09-18T22:55:39Z","download_count":1254487},{"id":"adwaita-pastel","name":"Adwaita Pastel","version":"0.0.2","description":null,"authors":[],"repository":"https://github.com/x/y","schema_version":1,"wasm_api_version":null,"provides":[],"published_at":"2024-08-19T15:19:48Z","download_count":65514}]}"#;

    #[::core::prelude::v1::test]
    fn parses_registry_answer() {
        let entries = parse_registry(SAMPLE).expect("parse");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "catppuccin");
        assert_eq!(entries[0].download_count, 1_254_487);
        assert_eq!(entries[0].provides, vec!["themes".to_string()]);
        assert_eq!(entries[1].description, None);
    }

    #[::core::prelude::v1::test]
    fn rejects_garbage() {
        assert!(parse_registry("not json").is_err());
    }

    #[::core::prelude::v1::test]
    fn labels_and_counts() {
        assert_eq!(provides_label(&["themes".to_string(), "icon-themes".to_string()]), "Themes, Icon themes");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_254_487), "1.3M");
        assert_eq!(format_count(65_514), "65.5K");
    }
}
