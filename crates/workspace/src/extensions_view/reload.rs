use extensions::extensions_root;
use gpui_kit::App;
use gpui_kit::component::theme::ThemeRegistry;

/// Adds a freshly installed extension's theme files to the theme picker. Icon themes are scanned from disk on demand.
pub(super) fn load_extension_themes(id: &str, cx: &mut App) {
    let Some(root) = extensions_root() else { return };
    let Ok(entries) = std::fs::read_dir(root.join(id).join("themes")) else { return };
    for path in entries.filter_map(|entry| entry.ok()).map(|entry| entry.path()) {
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(&text) {
            eprintln!("mirai: skipped theme {}: {error:#}", path.display());
        }
    }
}
