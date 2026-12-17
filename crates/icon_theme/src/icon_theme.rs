pub mod schema;
mod loader;
mod lookup;
mod vscode_format;

pub use loader::{IconTheme, load_icon_themes};
pub use vscode_format::{LanguageSuffixes, load_vscode_icon_theme};
