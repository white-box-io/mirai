//! Languages from installed VS Code extensions: which files they open and their editing rules
//! (brackets, auto-closing pairs, indentation). Kept apart from the Zed extension languages, so
//! either side can be removed on its own.

use gpui_component::input::language_config::LanguageConfig;
use gpui_component::input::{AutoClosingPair, BracketPair, IndentationRules, SyntaxContext, set_language_config};
use gpui_kit::App;
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use vscode_ext::{LanguageSettings, installed_languages};

/// The Mirai language a VS Code extension declares for this file. Names are interned once.
pub(crate) fn language_for_path(path: &Path) -> Option<&'static str> {
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let name = installed_languages().language_for_path(path)?;
    let mut names = NAMES.get_or_init(Default::default).lock().ok()?;
    if let Some(known) = names.get(name) {
        return Some(known);
    }
    let interned: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.insert(interned);
    Some(interned)
}

/// Registers the editing rules of every VS Code language Mirai has no rules for itself.
pub fn register_language_settings(cx: &mut App) {
    for (name, settings) in installed_languages().language_settings() {
        if crate::language::is_built_in(&name) {
            continue;
        }
        set_language_config(&name, language_config(&settings), cx);
    }
}

fn language_config(settings: &LanguageSettings) -> LanguageConfig {
    let mut config = LanguageConfig::default();
    if !settings.brackets.is_empty() {
        config = config.brackets(settings.brackets.iter().map(|(open, close)| BracketPair::new(open.clone(), close.clone())));
    }
    if !settings.auto_closing_pairs.is_empty() {
        config = config.auto_closing_pairs(settings.auto_closing_pairs.iter().map(|pair| {
            let mut not_in = Vec::new();
            if pair.not_in_string {
                not_in.push(SyntaxContext::String);
            }
            if pair.not_in_comment {
                not_in.push(SyntaxContext::Comment);
            }
            AutoClosingPair::new(pair.open.clone(), pair.close.clone()).not_in(not_in)
        }));
    }
    if let Some(before) = &settings.auto_close_before {
        config = config.auto_close_before(before.clone());
    }
    if let Some(rules) = indentation_rules(settings) {
        config = config.indentation_rules(rules);
    }
    config
}

/// VS Code writes these patterns for Oniguruma. One that Rust's regex cannot read is left out.
fn indentation_rules(settings: &LanguageSettings) -> Option<IndentationRules> {
    let compile = |pattern: &Option<String>| pattern.as_deref().and_then(|pattern| Regex::new(pattern).ok()).map(Arc::new);
    let mut rules = IndentationRules::default();
    rules.increase_indent_pattern = compile(&settings.increase_indent);
    rules.decrease_indent_pattern = compile(&settings.decrease_indent);
    (rules.increase_indent_pattern.is_some() || rules.decrease_indent_pattern.is_some()).then_some(rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vscode_ext::AutoClosePair;

    #[::core::prelude::v1::test]
    fn settings_become_an_editing_config() {
        let settings = LanguageSettings {
            brackets: vec![("do".into(), "end".into()), ("(".into(), ")".into())],
            auto_closing_pairs: vec![AutoClosePair { open: "\"".into(), close: "\"".into(), not_in_string: true, not_in_comment: false }],
            auto_close_before: Some(";)".into()),
            increase_indent: Some(r"^\s*(def|if)\b.*$".into()),
            // A lookbehind is Oniguruma-only, so it is dropped rather than failing the language.
            decrease_indent: Some(r"(?<!x)^\s*end\b".into()),
            ..Default::default()
        };
        let config = language_config(&settings);
        assert_eq!(config.brackets.len(), 2);
        assert_eq!(config.brackets[0].open.as_ref(), "do");
        let pairs = config.auto_closing_pairs.as_ref().expect("pairs");
        assert_eq!(pairs[0].not_in, vec![SyntaxContext::String]);
        assert_eq!(config.auto_close_before.as_ref(), ";)");
        let rules = config.indentation_rules.as_ref().expect("rules");
        assert!(rules.increase_indent_pattern.is_some());
        assert!(rules.decrease_indent_pattern.is_none());
    }

    #[::core::prelude::v1::test]
    fn empty_settings_keep_the_defaults() {
        let config = language_config(&LanguageSettings::default());
        assert_eq!(config.brackets, LanguageConfig::default().brackets);
        assert!(config.indentation_rules.is_none());
    }
}
