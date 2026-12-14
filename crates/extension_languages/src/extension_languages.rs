//! Languages from installed Zed extensions (`~/.mirai/extensions/<id>/`).

mod language_config;
mod scan;
mod suffix_map;
mod wasm_grammar;

pub use language_config::{BracketPair, ExtensionLanguageConfig, parse_language_config};
pub use scan::{extensions_root, register_installed_languages};
pub use suffix_map::language_name_for_path;
pub use wasm_grammar::wasm_parser_factory;

/// Call once at startup. Cheap: the wasm engine is only created when a grammar is first parsed.
pub fn load_installed_languages() -> usize {
    extensions_root()
        .map(|root| register_installed_languages(&root))
        .unwrap_or(0)
}
