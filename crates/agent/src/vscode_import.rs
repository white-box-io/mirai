// Ported from rscode (https://github.com/rokartur/rscode, commit f8fa477fa15), Apache-2.0. Modified for Mirai.
//! Import from VS Code, Cursor, VSCodium or Windsurf: the editor settings Mirai has, the user snippets, and the
//! extension list and colour theme (found and reported, not installed). Finding the editors, reading their user
//! data folder and leaving out extensions Mirai has no use for come from rscode's settings import; mapping the
//! settings onto Mirai's preferences and merging the snippets are Mirai's.
//! Only what the other editor's settings.json sets is imported, so Mirai keeps its own defaults for the rest.
//! Nothing is overwritten that Mirai already has: snippets with a name Mirai has are skipped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use serde_json::{Map, Value};

use crate::store::Preferences;

/// An editor whose user data can be imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: &'static str,
    /// `<user data>/User`: settings.json, keybindings.json and snippets/.
    pub user_dir: PathBuf,
    /// The extensions folder with its `extensions.json`.
    pub extensions_dir: PathBuf,
}

/// The editors found on this computer.
pub fn sources() -> Vec<Source> {
    let home = paths::home_dir();
    // Electron's appData: %APPDATA% on Windows, ~/Library/Application Support on macOS, ~/.config elsewhere.
    let support = if cfg!(windows) {
        std::env::var_os("APPDATA").map_or_else(|| home.join("AppData").join("Roaming"), PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join(".config")
    };
    sources_in(&home, &support)
}

fn sources_in(home: &Path, support: &Path) -> Vec<Source> {
    let source = |name, folder: &str, extensions: &str| Source { name, user_dir: support.join(folder).join("User"), extensions_dir: home.join(extensions).join("extensions") };
    let all = [source("VS Code", "Code", ".vscode"), source("Cursor", "Cursor", ".cursor"), source("VSCodium", "VSCodium", ".vscode-oss"), source("Windsurf", "Windsurf", ".windsurf")];
    all.into_iter().filter(|source| source.user_dir.is_dir() || source.extensions_dir.is_dir()).collect()
}

/// What one editor holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Import {
    pub settings: Map<String, Value>,
    /// Snippet files of the snippets folder: `<language>.json` and `*.code-snippets`.
    pub snippets: Vec<PathBuf>,
    /// Gallery extension ids, lowercased, without the AI, remote and editor-specific ones.
    pub extensions: Vec<String>,
    /// Entries of keybindings.json; not imported yet, only counted.
    pub keybindings: usize,
}

/// Extension id prefixes of features Mirai has its own way of doing, or that need the other editor: AI, remote,
/// Live Share and the editors' own extensions (rscode's list).
const LEFT_OUT_EXTENSIONS: [&str; 11] = [
    "github.copilot",
    "ms-vscode-remote.",
    "ms-vscode.remote-",
    "ms-vsliveshare.",
    "ms-azuretools.vscode-azure-github-copilot",
    "visualstudioexptteam.",
    "anysphere.",
    "ms-toolsai.vscode-ai",
    "ms-vscode.vscode-speech",
    "github.remotehub",
    "codeium.",
];

fn is_left_out_extension(id: &str) -> bool {
    LEFT_OUT_EXTENSIONS.iter().any(|prefix| id.starts_with(prefix))
}

fn read_jsonc(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&office::connection::strip_json_comments(&text)).ok()
}

pub fn read(source: &Source) -> Import {
    let mut import = Import::default();
    if let Some(Value::Object(settings)) = read_jsonc(&source.user_dir.join("settings.json")) {
        import.settings = settings;
    }
    if let Some(Value::Array(keybindings)) = read_jsonc(&source.user_dir.join("keybindings.json")) {
        import.keybindings = keybindings.len();
    }
    for entry in std::fs::read_dir(source.user_dir.join("snippets")).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|extension| extension == "json" || extension == "code-snippets") {
            import.snippets.push(path);
        }
    }
    import.snippets.sort();
    import.extensions = extension_ids(&source.extensions_dir).into_iter().filter(|id| !is_left_out_extension(id)).collect();
    import
}

fn extension_ids(folder: &Path) -> Vec<String> {
    let mut ids: Vec<String> = match read_jsonc(&folder.join("extensions.json")) {
        Some(Value::Array(entries)) => entries.iter().filter_map(|entry| entry["identifier"]["id"].as_str().map(str::to_lowercase)).collect(),
        _ => std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().join("package.json").is_file())
            .filter_map(|entry| entry.file_name().to_string_lossy().rsplit_once('-').map(|(id, _)| id.to_lowercase()))
            .collect(),
    };
    ids.sort();
    ids.dedup();
    ids
}

/// The per-language format on save group (editor_pane's FORMAT_GROUPS) of a VS Code language id.
fn format_group(language: &str) -> Option<&'static str> {
    Some(match language {
        "php" => "php",
        "javascript" | "typescript" | "javascriptreact" | "typescriptreact" => "js/ts",
        "css" => "css",
        "html" => "html",
        "json" | "jsonc" => "json",
        "rust" => "rust",
        "python" => "python",
        "markdown" => "md",
        _ => return None,
    })
}

/// Mirai's language name (editor_pane's `language::name_for`) for a VS Code language id.
fn mirai_language(language: &str) -> &str {
    match language {
        "shellscript" => "bash",
        "typescriptreact" => "tsx",
        "javascriptreact" => "javascript",
        "jsonc" => "json",
        "c#" => "csharp",
        other => other,
    }
}

/// Sets each Mirai preference that `settings` has a value for. Returns what changed, as short labels.
pub fn apply_settings(settings: &Map<String, Value>, preferences: &mut Preferences) -> Vec<String> {
    let mut changed = Vec::new();
    let flag = |key: &str| settings.get(key).and_then(Value::as_bool);
    let text = |key: &str| settings.get(key).and_then(Value::as_str);
    if let Some(size) = settings.get("editor.tabSize").and_then(Value::as_u64).filter(|size| (1..=16).contains(size)) {
        preferences.editor_tab_size = size as usize;
        changed.push(format!("tab size {size}"));
    }
    if let Some(wrap) = text("editor.wordWrap") {
        preferences.editor_no_wrap = wrap == "off";
        changed.push(format!("word wrap {}", if wrap == "off" { "off" } else { "on" }));
    }
    if let Some(whitespace) = text("editor.renderWhitespace") {
        // Mirai shows whitespace always or never; VS Code's "selection" (its default) reads as never.
        preferences.editor_show_whitespace = matches!(whitespace, "all" | "boundary" | "trailing");
        changed.push(format!("show whitespace {}", if preferences.editor_show_whitespace { "on" } else { "off" }));
    }
    let mut switch = |key: &str, label: &str, off: &mut bool| {
        if let Some(on) = flag(key) {
            *off = !on;
            changed.push(format!("{label} {}", if on { "on" } else { "off" }));
        }
    };
    switch("editor.minimap.enabled", "minimap", &mut preferences.editor_minimap_off);
    switch("editor.stickyScroll.enabled", "sticky scroll", &mut preferences.editor_sticky_scroll_off);
    switch("workbench.editor.enablePreview", "preview tabs", &mut preferences.editor_preview_tabs_off);
    switch("editor.formatOnSave", "format on save", &mut preferences.format_on_save_off);
    switch("git.blame.editorDecoration.enabled", "inline blame", &mut preferences.editor_inline_blame_off);
    if let Some(save) = text("files.autoSave") {
        let mode = match save {
            "afterDelay" => "delay",
            "onFocusChange" | "onWindowChange" => "focus",
            _ => "off",
        };
        preferences.editor_auto_save = mode.to_string();
        changed.push(format!("auto save {mode}"));
    }
    // Language blocks like "[php]" or "[javascript][typescript]".
    for (key, block) in settings {
        let Some(on) = block.get("editor.formatOnSave").and_then(Value::as_bool) else { continue };
        let languages = key.strip_prefix('[').and_then(|key| key.strip_suffix(']'));
        for language in languages.into_iter().flat_map(|languages| languages.split("][")) {
            if let Some(group) = format_group(language) {
                preferences.format_on_save_languages.insert(group.to_string(), on);
                changed.push(format!("format {group} on save {}", if on { "on" } else { "off" }));
            }
        }
    }
    changed.sort();
    changed.dedup();
    changed
}

/// Snippets added and files that could not be read or written.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SnippetReport {
    pub added: usize,
    pub failed: Vec<String>,
}

/// Merges the snippet files into `snippets_dir` (Mirai reads `<language>.json` and the shared `snippets.json`).
/// A `.code-snippets` entry goes to each language of its `scope`, or to snippets.json without one. Snippets whose
/// name the target file already has are left as they are.
pub fn merge_snippets(files: &[PathBuf], snippets_dir: &Path) -> SnippetReport {
    let mut report = SnippetReport::default();
    let mut targets: BTreeMap<String, Vec<(String, Value)>> = BTreeMap::new();
    for file in files {
        let Some(Value::Object(snippets)) = read_jsonc(file) else {
            report.failed.push(file.display().to_string());
            continue;
        };
        let shared = file.extension().is_some_and(|extension| extension == "code-snippets");
        let stem = file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        for (name, mut snippet) in snippets {
            let scopes: Vec<String> = if shared {
                snippet.get("scope").and_then(Value::as_str).map(|scope| scope.split(',').map(|language| mirai_language(language.trim()).to_string()).filter(|language| !language.is_empty()).collect()).unwrap_or_default()
            } else {
                vec![mirai_language(&stem).to_string()]
            };
            if let Value::Object(fields) = &mut snippet {
                fields.remove("scope");
            }
            let names = if scopes.is_empty() { vec!["snippets".to_string()] } else { scopes };
            for target in names {
                targets.entry(target).or_default().push((name.clone(), snippet.clone()));
            }
        }
    }
    for (target, snippets) in targets {
        let path = snippets_dir.join(format!("{target}.json"));
        let mut existing = match path.exists() {
            true => match read_jsonc(&path) {
                Some(Value::Object(existing)) => existing,
                _ => {
                    report.failed.push(path.display().to_string());
                    continue;
                }
            },
            false => Map::new(),
        };
        let before = existing.len();
        for (name, snippet) in snippets {
            existing.entry(name).or_insert(snippet);
        }
        if existing.len() == before {
            continue;
        }
        let written = std::fs::create_dir_all(snippets_dir).and_then(|()| std::fs::write(&path, serde_json::to_string_pretty(&Value::Object(existing.clone())).unwrap_or_default()));
        match written {
            Ok(()) => report.added += existing.len() - before,
            Err(_) => report.failed.push(path.display().to_string()),
        }
    }
    report
}

/// What an import did, for the notice and the Settings page.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub source: String,
    pub settings: Vec<String>,
    pub snippets: SnippetReport,
    /// Extensions installed there, for installing from Open VSX later.
    pub extensions: Vec<String>,
    /// `workbench.colorTheme`, not applied.
    pub theme: Option<String>,
    pub keybindings: usize,
}

impl Report {
    pub fn summary(&self) -> String {
        let mut parts = vec![format!("{} settings", self.settings.len()), format!("{} snippets", self.snippets.added)];
        let mut found = Vec::new();
        if !self.extensions.is_empty() {
            found.push(format!("{} extensions", self.extensions.len()));
        }
        if let Some(theme) = &self.theme {
            found.push(format!("the {theme} theme"));
        }
        if self.keybindings > 0 {
            found.push(format!("{} keybindings", self.keybindings));
        }
        if !self.snippets.failed.is_empty() {
            parts.push(format!("{} snippet files skipped", self.snippets.failed.len()));
        }
        let mut summary = format!("imported from {}: {}", self.source, parts.join(", "));
        if !found.is_empty() {
            summary.push_str(&format!("; found {} but did not import them", found.join(", ")));
        }
        summary
    }
}

/// Imports `source` into Mirai: preferences (preferences.json copied to preferences.json.bak first) and snippets.
pub fn import(source: &Source) -> Result<Report> {
    let read = read(source);
    let mut preferences = crate::store::load_preferences();
    let settings = apply_settings(&read.settings, &mut preferences);
    if !settings.is_empty() {
        let file = crate::store::preferences_path();
        if file.exists() {
            let mut backup = file.as_os_str().to_owned();
            backup.push(".bak");
            std::fs::copy(&file, PathBuf::from(backup)).with_context(|| format!("back up {}", file.display()))?;
        }
        crate::store::save_preferences(&preferences);
    }
    let snippets = merge_snippets(&read.snippets, &paths::mirai_dir().join("snippets"));
    Ok(Report {
        source: source.name.to_string(),
        settings,
        snippets,
        extensions: read.extensions,
        theme: read.settings.get("workbench.colorTheme").and_then(Value::as_str).map(str::to_string),
        keybindings: read.keybindings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-vscode-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn finds_editors_with_a_user_folder_or_extensions() {
        let home = temp("sources");
        let support = home.join("support");
        std::fs::create_dir_all(support.join("Code/User")).unwrap();
        std::fs::create_dir_all(home.join(".cursor/extensions")).unwrap();
        let names: Vec<&str> = sources_in(&home, &support).iter().map(|source| source.name).collect();
        assert_eq!(names, ["VS Code", "Cursor"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_settings_with_comments_and_lists_extensions() {
        let home = temp("read");
        let user = home.join("User");
        std::fs::create_dir_all(user.join("snippets")).unwrap();
        std::fs::write(user.join("settings.json"), "{\n  // tabs\n  \"editor.tabSize\": 2,\n  \"files.autoSave\": \"afterDelay\",\n}\n").unwrap();
        std::fs::write(user.join("keybindings.json"), "[{\"key\": \"ctrl+k\", \"command\": \"x\"}]").unwrap();
        std::fs::write(user.join("snippets/php.json"), "{}").unwrap();
        std::fs::write(user.join("snippets/notes.txt"), "").unwrap();
        let extensions = home.join("extensions");
        std::fs::create_dir_all(&extensions).unwrap();
        std::fs::write(extensions.join("extensions.json"), json!([{"identifier": {"id": "Rust-Lang.Rust-Analyzer"}}, {"identifier": {"id": "GitHub.copilot"}}]).to_string()).unwrap();
        let import = read(&Source { name: "VS Code", user_dir: user, extensions_dir: extensions });
        assert_eq!(import.settings.get("editor.tabSize"), Some(&json!(2)));
        assert_eq!(import.keybindings, 1);
        assert_eq!(import.snippets.len(), 1);
        assert_eq!(import.extensions, ["rust-lang.rust-analyzer"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn maps_settings_onto_preferences() {
        let settings = json!({
            "editor.tabSize": 2,
            "editor.wordWrap": "off",
            "editor.renderWhitespace": "selection",
            "editor.minimap.enabled": false,
            "editor.formatOnSave": true,
            "files.autoSave": "onFocusChange",
            "[javascript][typescript]": {"editor.formatOnSave": false},
            "[go]": {"editor.formatOnSave": true},
            "editor.fontSize": 15,
        });
        let mut preferences = Preferences::default();
        let changed = apply_settings(settings.as_object().unwrap(), &mut preferences);
        assert_eq!(preferences.editor_tab_size, 2);
        assert!(preferences.editor_no_wrap);
        assert!(!preferences.editor_show_whitespace);
        assert!(preferences.editor_minimap_off);
        assert!(!preferences.format_on_save_off);
        assert_eq!(preferences.editor_auto_save, "focus");
        assert_eq!(preferences.format_on_save_languages.get("js/ts"), Some(&false));
        assert_eq!(preferences.format_on_save_languages.len(), 1);
        assert_eq!(changed.len(), 7);
    }

    #[test]
    fn settings_it_does_not_set_keep_mirais_values() {
        let mut preferences = Preferences { editor_tab_size: 8, ..Preferences::default() };
        assert!(apply_settings(&Map::new(), &mut preferences).is_empty());
        assert_eq!(preferences.editor_tab_size, 8);
    }

    #[test]
    fn merges_snippets_without_overwriting() {
        let home = temp("snippets");
        let from = home.join("from");
        let to = home.join("to");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("typescriptreact.json"), "{\n // comment\n \"Component\": {\"prefix\": \"rfc\", \"body\": [\"x\"]},\n}").unwrap();
        std::fs::write(from.join("mine.code-snippets"), json!({"Log": {"scope": "javascript,typescript", "prefix": "log", "body": "console.log($1)"}, "Todo": {"prefix": "todo", "body": "TODO"}}).to_string()).unwrap();
        std::fs::write(to.join("javascript.json"), json!({"Log": {"prefix": "lg", "body": "mine"}}).to_string()).unwrap();
        let files = vec![from.join("mine.code-snippets"), from.join("typescriptreact.json")];
        let report = merge_snippets(&files, &to);
        assert_eq!(report, SnippetReport { added: 3, failed: Vec::new() });
        let read = |name: &str| read_jsonc(&to.join(name)).unwrap();
        assert_eq!(read("javascript.json")["Log"]["body"], json!("mine"));
        assert_eq!(read("typescript.json")["Log"]["prefix"], json!("log"));
        assert!(read("typescript.json")["Log"].get("scope").is_none());
        assert_eq!(read("tsx.json")["Component"]["prefix"], json!("rfc"));
        assert_eq!(read("snippets.json")["Todo"]["body"], json!("TODO"));
        assert_eq!(merge_snippets(&files, &to).added, 0);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn summary_names_what_was_found_but_not_imported() {
        let report = Report { source: "Cursor".into(), settings: vec!["tab size 2".into()], snippets: SnippetReport { added: 4, failed: Vec::new() }, extensions: vec!["a.b".into()], theme: Some("One Dark Pro".into()), keybindings: 0 };
        assert_eq!(report.summary(), "imported from Cursor: 1 settings, 4 snippets; found 1 extensions, the One Dark Pro theme but did not import them");
    }
}
