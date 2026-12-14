//! Find installed extensions and register their languages.

use std::fs;
use std::path::{Path, PathBuf};

use gpui_component::highlighter::{GrammarConfig, LanguageRegistry};

use crate::language_config::{ExtensionLanguageConfig, parse_language_config};
use crate::suffix_map::register_suffix;
use crate::wasm_grammar::wasm_parser_factory;

pub fn extensions_root() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("extensions"))
}

/// Registers every language of every installed extension. Returns how many were registered.
pub fn register_installed_languages(root: &Path) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| register_extension_languages(&entry.path()))
        .sum()
}

fn register_extension_languages(extension_dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(extension_dir.join("languages")) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|language_dir| language_dir.is_dir())
        .filter(|language_dir| register_language(extension_dir, language_dir))
        .count()
}

fn register_language(extension_dir: &Path, language_dir: &Path) -> bool {
    let Ok(source) = fs::read_to_string(language_dir.join("config.toml")) else {
        return false;
    };
    let Ok(config) = parse_language_config(&source) else {
        return false;
    };
    let wasm_path = extension_dir
        .join("grammars")
        .join(format!("{}.wasm", config.grammar));
    if !wasm_path.is_file() {
        return false;
    }
    register_with_registry(&config, language_dir, wasm_path)
}

fn register_with_registry(
    config: &ExtensionLanguageConfig,
    language_dir: &Path,
    wasm_path: PathBuf,
) -> bool {
    let registry = LanguageRegistry::singleton();
    let registry_name = config.name.to_lowercase();
    for suffix in &config.path_suffixes {
        register_suffix(suffix, &registry_name);
    }
    if registry.language(&registry_name).is_some() {
        return false;
    }
    let mut grammar_config = GrammarConfig::plain(registry_name.clone());
    grammar_config.highlights = read_query(language_dir, "highlights.scm").into();
    grammar_config.injections = read_query(language_dir, "injections.scm").into();
    registry.register(&registry_name, &grammar_config);
    registry.register_parser_factory(
        &registry_name,
        wasm_parser_factory(config.grammar.clone(), wasm_path),
    );
    true
}

fn read_query(language_dir: &Path, file_name: &str) -> String {
    fs::read_to_string(language_dir.join(file_name)).unwrap_or_default()
}
