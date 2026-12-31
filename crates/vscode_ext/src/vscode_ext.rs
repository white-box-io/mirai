//! VS Code extensions in Mirai, without running any JavaScript: install from Open VSX, then use what
//! the extension declares — colour themes, snippets, language settings and TextMate grammars.
//!
//! This crate stands on its own and does not touch the Zed extension crates, so those can be retired later.

pub mod debug_adapters;
mod details;
mod disabled;
mod features;
mod http;
mod install;
mod install_file;
pub mod jsonc;
mod language_config;
mod language_ids;
mod languages;
mod manifest;
mod openvsx;
mod js_debug_dap;
mod programs;
mod remove;
mod tar_reader;
mod theme_convert;
mod vsix;

pub use details::{Details, cached_icon, details, fetch_text, folder_size, local_changelog, local_readme};
pub use disabled::{disabled_ids, is_disabled, set_disabled};
pub use features::{FeatureGroup, features, local_features, remote_features};
pub use install::{install, install_vsix, installed, installed_all, installed_in, vscode_extensions_root};
pub use remove::{Removal, finish_pending_removals, uninstall};
pub use install_file::install_vsix_file;
pub use language_config::{AutoClosePair, LanguageSettings, parse_language_settings};
pub use language_ids::{mirai_language_name, vscode_ids_for};
pub use languages::{LanguageIndex, installed_languages};
pub use manifest::{Contributions, GrammarContribution, IconThemeContribution, InstalledExtension, LanguageContribution, SnippetContribution, ThemeContribution, read_extension};
pub use openvsx::{Listing, latest, search, split_id, target_platform};
pub use theme_convert::convert_theme;

/// A fresh, empty folder for one test.
#[cfg(test)]
pub(crate) fn test_folder(name: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("mirai-vscode-ext-{name}-{}-{unique}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).expect("create test folder");
    folder
}
