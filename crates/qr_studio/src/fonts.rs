//! System fonts, loaded once and shared by the preview and the exports.

use std::sync::{Arc, OnceLock};

use usvg::fontdb::Database;

fn database() -> &'static Arc<Database> {
    static DATABASE: OnceLock<Arc<Database>> = OnceLock::new();
    DATABASE.get_or_init(|| {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        fonts.set_sans_serif_family("Arial");
        fonts.set_serif_family("Times New Roman");
        fonts.set_monospace_family("Consolas");
        Arc::new(fonts)
    })
}

/// Parse options that know the system fonts.
pub fn parse_options() -> usvg::Options<'static> {
    usvg::Options { fontdb: database().clone(), ..usvg::Options::default() }
}

/// Installed font family names, sorted, no duplicates.
pub fn family_names() -> Vec<String> {
    let mut names: Vec<String> = database().faces().filter_map(|face| face.families.first().map(|(name, _)| name.clone())).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}
