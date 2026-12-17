//! Every language the installed VS Code extensions declare: which files it opens, its editing
//! settings, its snippet files and its TextMate grammar, keyed by Mirai language name.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::{GrammarContribution, InstalledExtension, LanguageSettings, mirai_language_name, parse_language_settings};

#[derive(Debug, Default)]
pub struct LanguageIndex {
    /// Lowercased suffix with its leading dot (".ex", ".d.ts"), then the Mirai name.
    suffixes: Vec<(String, String)>,
    /// Lowercased file name ("makefile"), then the Mirai name.
    file_names: Vec<(String, String)>,
    configurations: Vec<(String, PathBuf)>,
    snippets: Vec<(String, PathBuf)>,
    grammars: Vec<(String, GrammarContribution)>,
}

/// The index of the extensions installed when Mirai started. Installing more needs a restart.
pub fn installed_languages() -> &'static LanguageIndex {
    static INDEX: OnceLock<LanguageIndex> = OnceLock::new();
    INDEX.get_or_init(|| LanguageIndex::from_extensions(&crate::installed()))
}

impl LanguageIndex {
    pub fn from_extensions(extensions: &[InstalledExtension]) -> Self {
        let mut index = Self::default();
        for extension in extensions {
            let contributes = &extension.contributes;
            for language in &contributes.languages {
                let name = mirai_language_name(&language.id);
                for suffix in &language.extensions {
                    let suffix = suffix.to_lowercase();
                    let suffix = if suffix.starts_with('.') { suffix } else { format!(".{suffix}") };
                    index.suffixes.push((suffix, name.clone()));
                }
                index.file_names.extend(language.filenames.iter().map(|file| (file.to_lowercase(), name.clone())));
                if let Some(configuration) = &language.configuration {
                    index.configurations.push((name.clone(), configuration.clone()));
                }
            }
            for snippet in &contributes.snippets {
                index.snippets.push((mirai_language_name(&snippet.language), snippet.path.clone()));
            }
            for grammar in &contributes.grammars {
                if let Some(language) = &grammar.language {
                    index.grammars.push((mirai_language_name(language), grammar.clone()));
                }
            }
        }
        index
    }

    /// The Mirai language for a file name: an exact file name first, then the longest suffix.
    pub fn language_for_file_name(&self, file_name: &str) -> Option<&str> {
        let lower = file_name.to_lowercase();
        if let Some((_, name)) = self.file_names.iter().find(|(file, _)| *file == lower) {
            return Some(name);
        }
        self.suffixes
            .iter()
            .filter(|(suffix, _)| lower.len() > suffix.len() && lower.ends_with(suffix.as_str()))
            .max_by_key(|(suffix, _)| suffix.len())
            .map(|(_, name)| name.as_str())
    }

    pub fn language_for_path(&self, path: &Path) -> Option<&str> {
        self.language_for_file_name(path.file_name()?.to_str()?)
    }

    /// Mirai names of every language with a TextMate grammar, sorted and without repeats.
    pub fn languages_with_grammars(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.grammars.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The grammar for a Mirai language; the first installed extension that has one wins.
    pub fn grammar_for(&self, language: &str) -> Option<&GrammarContribution> {
        self.grammars.iter().find(|(name, _)| name == language).map(|(_, grammar)| grammar)
    }

    pub fn grammars(&self) -> impl Iterator<Item = &GrammarContribution> {
        self.grammars.iter().map(|(_, grammar)| grammar)
    }

    pub fn snippet_files(&self, language: &str) -> Vec<&Path> {
        self.snippets.iter().filter(|(name, _)| name == language).map(|(_, path)| path.as_path()).collect()
    }

    /// Editing settings per Mirai language, read from disk; the first readable file for a name wins.
    pub fn language_settings(&self) -> Vec<(String, LanguageSettings)> {
        let mut settings: Vec<(String, LanguageSettings)> = Vec::new();
        for (name, path) in &self.configurations {
            if settings.iter().any(|(known, _)| known == name) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(path) else { continue };
            match parse_language_settings(&text) {
                Ok(parsed) => settings.push((name.clone(), parsed)),
                Err(error) => eprintln!("mirai: skipped VS Code language settings {}: {error:#}", path.display()),
            }
        }
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Contributions, LanguageContribution, SnippetContribution};

    fn extension(languages: Vec<LanguageContribution>, grammars: Vec<GrammarContribution>, snippets: Vec<SnippetContribution>) -> InstalledExtension {
        InstalledExtension { id: "pub.lang".into(), contributes: Contributions { languages, grammars, snippets, themes: Vec::new(), icon_themes: Vec::new() }, ..Default::default() }
    }

    #[test]
    fn file_names_win_then_the_longest_suffix() {
        let languages = vec![
            LanguageContribution { id: "elixir".into(), extensions: vec![".ex".into(), ".exs".into()], ..Default::default() },
            LanguageContribution { id: "typescript".into(), extensions: vec![".ts".into()], ..Default::default() },
            LanguageContribution { id: "dts".into(), extensions: vec![".d.ts".into()], ..Default::default() },
            LanguageContribution { id: "makefile".into(), extensions: vec![".mk".into()], filenames: vec!["Makefile".into()], ..Default::default() },
        ];
        let index = LanguageIndex::from_extensions(&[extension(languages, Vec::new(), Vec::new())]);
        assert_eq!(index.language_for_file_name("mix.EXS"), Some("elixir"));
        assert_eq!(index.language_for_file_name("types.d.ts"), Some("dts"));
        assert_eq!(index.language_for_file_name("main.ts"), Some("typescript"));
        assert_eq!(index.language_for_file_name("makefile"), Some("makefile"));
        assert_eq!(index.language_for_file_name(".ex"), None);
        assert_eq!(index.language_for_file_name("notes.txt"), None);
    }

    #[test]
    fn grammars_and_snippets_use_mirai_names() {
        let grammars = vec![
            GrammarContribution { language: Some("shellscript".into()), scope_name: "source.shell".into(), ..Default::default() },
            GrammarContribution { language: None, scope_name: "injection.x".into(), ..Default::default() },
        ];
        let snippets = vec![SnippetContribution { language: "javascriptreact".into(), path: "s.json".into() }];
        let index = LanguageIndex::from_extensions(&[extension(Vec::new(), grammars, snippets)]);
        assert_eq!(index.languages_with_grammars(), ["bash"]);
        assert_eq!(index.grammar_for("bash").map(|g| g.scope_name.as_str()), Some("source.shell"));
        assert_eq!(index.grammars().count(), 1);
        assert_eq!(index.snippet_files("javascript"), [Path::new("s.json")]);
    }

    #[test]
    fn language_settings_are_read_once_per_name() {
        let folder = crate::test_folder("languages");
        let first = folder.join("first.json");
        std::fs::write(&first, r##"{ "comments": { "lineComment": "#" } }"##).unwrap();
        let languages = vec![
            LanguageContribution { id: "nim".into(), configuration: Some(folder.join("missing.json")), ..Default::default() },
            LanguageContribution { id: "nim".into(), configuration: Some(first), ..Default::default() },
            LanguageContribution { id: "nim".into(), configuration: Some(folder.join("other.json")), ..Default::default() },
        ];
        let index = LanguageIndex::from_extensions(&[extension(languages, Vec::new(), Vec::new())]);
        let settings = index.language_settings();
        assert_eq!(settings.len(), 1);
        assert_eq!(settings[0].1.line_comment.as_deref(), Some("#"));
    }
}
