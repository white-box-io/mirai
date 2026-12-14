//! The `[language_servers.*]` tables of an installed extension's `extension.toml`.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct ServerEntry {
    pub extension_id: String,
    pub language_server_id: String,
    pub language_names: Vec<String>,
    pub api_version: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawManifest {
    #[serde(default)]
    id: String,
    #[serde(default)]
    language_servers: BTreeMap<String, RawServer>,
    lib: Option<RawLib>,
}

#[derive(Deserialize, Default)]
struct RawServer {
    language: Option<String>,
    #[serde(default)]
    languages: Vec<String>,
}

#[derive(Deserialize)]
struct RawLib {
    kind: Option<String>,
    version: Option<String>,
}

/// Servers declared by one `extension.toml`. Extensions without a Rust lib have none we can run.
pub fn parse_server_entries(manifest_text: &str) -> Vec<ServerEntry> {
    let Ok(manifest) = toml::from_str::<RawManifest>(manifest_text) else { return Vec::new() };
    let Some(lib) = manifest.lib else { return Vec::new() };
    if lib.kind.as_deref() != Some("Rust") {
        return Vec::new();
    }
    manifest
        .language_servers
        .into_iter()
        .map(|(language_server_id, server)| ServerEntry {
            extension_id: manifest.id.clone(),
            language_server_id,
            language_names: language_names_of(server),
            api_version: lib.version.clone(),
        })
        .collect()
}

fn language_names_of(server: RawServer) -> Vec<String> {
    let mut names = server.languages;
    names.extend(server.language);
    names
}

/// Every runnable server of every extension folder under `extensions_root`.
pub fn installed_server_entries(extensions_root: &Path) -> Vec<ServerEntry> {
    let Ok(folders) = std::fs::read_dir(extensions_root) else { return Vec::new() };
    folders
        .flatten()
        .filter(|folder| folder.path().join("extension.wasm").is_file())
        .filter_map(|folder| std::fs::read_to_string(folder.path().join("extension.toml")).ok())
        .flat_map(|text| parse_server_entries(&text))
        .collect()
}

/// The first server whose language list names `language_name`, ignoring case.
pub fn find_server_for_language(entries: &[ServerEntry], language_name: &str) -> Option<ServerEntry> {
    entries.iter().find(|entry| entry.language_names.iter().any(|name| name.eq_ignore_ascii_case(language_name))).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZIG: &str = r#"
id = "zig"
[lib]
kind = "Rust"
version = "0.7.0"
[language_servers.zls]
language = "Zig"
languages = []
"#;

    const MANY: &str = r#"
id = "many"
[lib]
kind = "Rust"
[language_servers.first]
languages = ["Alpha", "Beta"]
"#;

    #[::core::prelude::v1::test]
    fn reads_the_single_language_key() {
        let entries = parse_server_entries(ZIG);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].language_server_id, "zls");
        assert_eq!(entries[0].language_names, ["Zig"]);
        assert_eq!(entries[0].api_version.as_deref(), Some("0.7.0"));
    }

    #[::core::prelude::v1::test]
    fn finds_servers_ignoring_case() {
        let mut entries = parse_server_entries(ZIG);
        entries.extend(parse_server_entries(MANY));
        assert_eq!(find_server_for_language(&entries, "zig").unwrap().extension_id, "zig");
        assert_eq!(find_server_for_language(&entries, "BETA").unwrap().language_server_id, "first");
        assert!(find_server_for_language(&entries, "rust").is_none());
    }

    #[::core::prelude::v1::test]
    fn extensions_without_a_rust_lib_have_no_servers() {
        assert!(parse_server_entries("id = \"x\"\n[language_servers.a]\nlanguage = \"A\"").is_empty());
        assert!(parse_server_entries("not toml [").is_empty());
    }
}
