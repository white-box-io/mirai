//! What an installed VS Code extension brings, read from its package.json.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Map, Value};

use crate::jsonc::parse_jsonc;

#[derive(Debug, Clone, Default)]
pub struct InstalledExtension {
    /// `publisher.name`, also the folder's name.
    pub id: String,
    pub folder: PathBuf,
    pub display_name: String,
    pub description: String,
    pub version: String,
    pub contributes: Contributions,
    /// `publisher` from package.json (the id's first part as written there).
    pub publisher: String,
    /// The extension runs code (`main` or `browser`), so the extension host loads it.
    pub has_code: bool,
    /// The icon file named by `icon`, when it is inside the folder.
    pub icon: Option<PathBuf>,
    pub categories: Vec<String>,
    /// `repository.url` (or the plain string), for the details page.
    pub repository: Option<String>,
    pub homepage: Option<String>,
}

impl InstalledExtension {
    /// VS Code ids are case-insensitive: `PKief.material-icon-theme` and `pkief.material-icon-theme` are one.
    pub fn has_id(&self, id: &str) -> bool {
        self.id.eq_ignore_ascii_case(id)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Contributions {
    pub themes: Vec<ThemeContribution>,
    pub icon_themes: Vec<IconThemeContribution>,
    pub snippets: Vec<SnippetContribution>,
    pub languages: Vec<LanguageContribution>,
    pub grammars: Vec<GrammarContribution>,
}

#[derive(Debug, Clone, Default)]
pub struct ThemeContribution {
    pub label: String,
    /// `vs`, `vs-dark`, `hc-black` or `hc-light`.
    pub ui_theme: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct IconThemeContribution {
    pub id: String,
    pub label: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct SnippetContribution {
    /// The VS Code language id.
    pub language: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct LanguageContribution {
    pub id: String,
    pub aliases: Vec<String>,
    /// With the leading dot, as package.json has them.
    pub extensions: Vec<String>,
    pub filenames: Vec<String>,
    pub configuration: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct GrammarContribution {
    pub language: Option<String>,
    pub scope_name: String,
    pub path: PathBuf,
    /// Scope name to VS Code language id.
    pub embedded_languages: Vec<(String, String)>,
}

impl Contributions {
    pub fn is_empty(&self) -> bool {
        self.themes.is_empty() && self.icon_themes.is_empty() && self.snippets.is_empty() && self.languages.is_empty() && self.grammars.is_empty()
    }

    /// Short labels of what is contributed, such as "themes" or "grammars", for the extensions list.
    pub fn kinds(&self) -> Vec<String> {
        let kinds = [("themes", !self.themes.is_empty()), ("icon themes", !self.icon_themes.is_empty()), ("snippets", !self.snippets.is_empty()), ("languages", !self.languages.is_empty()), ("grammars", !self.grammars.is_empty())];
        kinds.into_iter().filter(|(_, present)| *present).map(|(kind, _)| kind.to_string()).collect()
    }
}

/// Reads the extension in `folder`. Its id is the folder's name.
pub fn read_extension(folder: &Path) -> Result<InstalledExtension> {
    let text = std::fs::read_to_string(folder.join("package.json")).with_context(|| format!("reading {}", folder.join("package.json").display()))?;
    let mut manifest = parse_jsonc(&text).context("package.json is not valid JSON")?;
    if let Some(messages) = read_messages(folder) {
        replace_placeholders(&mut manifest, &messages);
    }
    let id = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let text_of = |key: &str| manifest.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let display_name = Some(text_of("displayName")).filter(|name| !name.is_empty()).unwrap_or_else(|| text_of("name"));
    let contributes = manifest.get("contributes").and_then(Value::as_object).map(|contributes| read_contributions(folder, contributes)).unwrap_or_default();
    let has_code = ["main", "browser"].iter().any(|key| manifest.get(*key).and_then(Value::as_str).is_some_and(|entry| !entry.trim().is_empty()));
    let icon = manifest.get("icon").and_then(Value::as_str).and_then(|path| inside(folder, path)).filter(|path| path.is_file());
    let repository = match manifest.get("repository") {
        Some(Value::String(url)) => Some(url.clone()),
        Some(value) => value.get("url").and_then(Value::as_str).map(str::to_string),
        None => None,
    };
    Ok(InstalledExtension {
        id,
        folder: folder.to_path_buf(),
        display_name,
        description: text_of("description"),
        version: text_of("version"),
        contributes,
        publisher: text_of("publisher"),
        has_code,
        icon,
        categories: strings(&manifest, "categories"),
        repository,
        homepage: Some(text_of("homepage")).filter(|url| !url.is_empty()),
    })
}

fn read_contributions(folder: &Path, contributes: &Map<String, Value>) -> Contributions {
    let list = |key: &str| contributes.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    Contributions {
        themes: list("themes").iter().filter_map(|theme| read_theme(folder, theme)).collect(),
        icon_themes: list("iconThemes").iter().filter_map(|theme| read_icon_theme(folder, theme)).collect(),
        snippets: list("snippets").iter().filter_map(|snippet| read_snippet(folder, snippet)).collect(),
        languages: list("languages").iter().filter_map(|language| read_language(folder, language)).collect(),
        grammars: list("grammars").iter().filter_map(|grammar| read_grammar(folder, grammar)).collect(),
    }
}

fn read_theme(folder: &Path, theme: &Value) -> Option<ThemeContribution> {
    let path = inside(folder, theme.get("path")?.as_str()?)?;
    let label = string(theme, "label").or_else(|| string(theme, "id")).unwrap_or_else(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default());
    Some(ThemeContribution { label, ui_theme: string(theme, "uiTheme").unwrap_or_else(|| "vs-dark".to_string()), path })
}

fn read_icon_theme(folder: &Path, theme: &Value) -> Option<IconThemeContribution> {
    let path = inside(folder, theme.get("path")?.as_str()?)?;
    let id = string(theme, "id").unwrap_or_default();
    let label = string(theme, "label").unwrap_or_else(|| id.clone());
    Some(IconThemeContribution { id, label, path })
}

fn read_snippet(folder: &Path, snippet: &Value) -> Option<SnippetContribution> {
    Some(SnippetContribution { language: string(snippet, "language")?, path: inside(folder, snippet.get("path")?.as_str()?)? })
}

fn read_language(folder: &Path, language: &Value) -> Option<LanguageContribution> {
    Some(LanguageContribution {
        id: string(language, "id")?,
        aliases: strings(language, "aliases"),
        extensions: strings(language, "extensions"),
        filenames: strings(language, "filenames"),
        configuration: language.get("configuration").and_then(Value::as_str).and_then(|path| inside(folder, path)),
    })
}

fn read_grammar(folder: &Path, grammar: &Value) -> Option<GrammarContribution> {
    let embedded_languages = grammar
        .get("embeddedLanguages")
        .and_then(Value::as_object)
        .map(|map| map.iter().filter_map(|(scope, language)| Some((scope.clone(), language.as_str()?.to_string()))).collect())
        .unwrap_or_default();
    Some(GrammarContribution { language: string(grammar, "language"), scope_name: string(grammar, "scopeName")?, path: inside(folder, grammar.get("path")?.as_str()?)?, embedded_languages })
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value.get(key).and_then(Value::as_array).map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

/// `relative` resolved against `folder`, or `None` when it would leave the folder.
pub(crate) fn inside(folder: &Path, relative: &str) -> Option<PathBuf> {
    let relative = relative.replace('\\', "/");
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for component in Path::new(&relative).components() {
        match component {
            Component::Normal(part) => parts.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.iter().fold(folder.to_path_buf(), |path, part| path.join(part)))
}

fn read_messages(folder: &Path) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(folder.join("package.nls.json")).ok()?;
    parse_jsonc(&text).ok()?.as_object().cloned()
}

/// Replaces `"%key%"` strings with their text from package.nls.json.
fn replace_placeholders(value: &mut Value, messages: &Map<String, Value>) {
    match value {
        Value::String(text) => {
            let key = text.strip_prefix('%').and_then(|rest| rest.strip_suffix('%'));
            let message = key.and_then(|key| messages.get(key)).and_then(|message| message.as_str().or_else(|| message.get("message")?.as_str()));
            if let Some(message) = message {
                *text = message.to_string();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| replace_placeholders(item, messages)),
        Value::Object(map) => map.values_mut().for_each(|item| replace_placeholders(item, messages)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder;

    #[test]
    fn reads_contributions_and_placeholders() {
        let folder = test_folder("manifest").join("demo.nim-lang");
        std::fs::create_dir_all(&folder).unwrap();
        let manifest = r#"{
            "name": "nim-lang", "displayName": "%display%", "version": "1.2.3", "description": "Nim support",
            "contributes": {
                "themes": [{"label": "Nim Dark", "uiTheme": "vs-dark", "path": "./themes/dark.json"}],
                "iconThemes": [{"id": "nim-icons", "label": "Nim Icons", "path": "./icons/theme.json"}],
                "snippets": [{"language": "nim", "path": "./snippets/nim.json"}],
                "languages": [
                    {"id": "nim", "aliases": ["Nim"], "extensions": [".nim", ".nims"], "configuration": "./language-configuration.json"},
                    {"id": "nim", "filenames": ["nim.cfg"]}
                ],
                "grammars": [{"language": "nim", "scopeName": "source.nim", "path": "./syntaxes/nim.json", "embeddedLanguages": {"meta.embedded.c": "c"}}],
                "commands": [{"command": "x"}]
            }
        }"#;
        std::fs::write(folder.join("package.json"), manifest).unwrap();
        std::fs::write(folder.join("package.nls.json"), r#"{"display": "Nim Language"}"#).unwrap();
        let extension = read_extension(&folder).unwrap();
        std::fs::remove_dir_all(folder.parent().unwrap()).ok();

        assert_eq!(extension.id, "demo.nim-lang");
        assert_eq!(extension.display_name, "Nim Language");
        assert_eq!(extension.version, "1.2.3");
        let contributes = extension.contributes;
        assert_eq!(contributes.themes[0].path, folder.join("themes").join("dark.json"));
        assert_eq!(contributes.icon_themes[0].label, "Nim Icons");
        assert_eq!(contributes.icon_themes[0].path, folder.join("icons").join("theme.json"));
        assert_eq!(contributes.snippets[0].language, "nim");
        assert_eq!(contributes.languages.len(), 2);
        assert_eq!(contributes.languages[0].extensions, vec![".nim", ".nims"]);
        assert_eq!(contributes.languages[1].filenames, vec!["nim.cfg"]);
        assert_eq!(contributes.grammars[0].scope_name, "source.nim");
        assert_eq!(contributes.grammars[0].embedded_languages, vec![("meta.embedded.c".to_string(), "c".to_string())]);
        assert_eq!(contributes.kinds(), vec!["themes", "icon themes", "snippets", "languages", "grammars"]);
    }

    #[test]
    fn paths_cannot_leave_the_folder() {
        let folder = Path::new("/x/ext");
        assert_eq!(inside(folder, "./a/../b.json"), Some(folder.join("b.json")));
        assert_eq!(inside(folder, "../other/b.json"), None);
        assert_eq!(inside(folder, "/etc/passwd"), None);
        assert_eq!(inside(folder, "a\\..\\..\\b"), None);
    }
}
