use super::*;
use std::path::PathBuf;
use std::sync::Arc;

pub const BUILT_IN_ICON_THEME: &str = "Seti (built-in)";

#[derive(Default)]
pub struct ActiveIconTheme(pub Option<Arc<icon_theme::IconTheme>>);

impl Global for ActiveIconTheme {}

/// Set while the built-in Seti icons were picked by name; with nothing picked the tree shows plain file icons.
struct SetiChosen(bool);

impl Global for SetiChosen {}

pub(super) fn seti_chosen(cx: &App) -> bool {
    cx.try_global::<SetiChosen>().is_some_and(|chosen| chosen.0)
}

fn language_suffixes(extensions: &[vscode_ext::InstalledExtension]) -> icon_theme::LanguageSuffixes {
    let mut suffixes = icon_theme::LanguageSuffixes::new();
    for language in extensions.iter().flat_map(|extension| &extension.contributes.languages) {
        let language_suffixes = language.extensions.iter().map(|suffix| suffix.trim_start_matches('.').to_string());
        suffixes.entry(language.id.clone()).or_default().extend(language_suffixes);
    }
    suffixes
}

fn load_contribution(contribution: &vscode_ext::IconThemeContribution, suffixes: &icon_theme::LanguageSuffixes) -> Vec<icon_theme::IconTheme> {
    let Ok(text) = std::fs::read_to_string(&contribution.path) else {
        return Vec::new();
    };
    match vscode_ext::jsonc::parse_jsonc(&text) {
        Ok(json) => icon_theme::load_vscode_icon_theme(&json, &contribution.path, &contribution.label, suffixes),
        Err(error) => {
            eprintln!("icon theme: skipped {}: {error}", contribution.path.display());
            Vec::new()
        }
    }
}

fn scan_icon_themes() -> Vec<icon_theme::IconTheme> {
    let extensions = vscode_ext::installed();
    let suffixes = language_suffixes(&extensions);
    extensions
        .iter()
        .flat_map(|extension| &extension.contributes.icon_themes)
        .flat_map(|contribution| load_contribution(contribution, &suffixes))
        .collect()
}

pub fn available_icon_themes() -> Vec<String> {
    let mut names = vec![BUILT_IN_ICON_THEME.to_string()];
    for theme in scan_icon_themes() {
        if !names.contains(&theme.name) {
            names.push(theme.name);
        }
    }
    names
}

fn pick_by_name(themes: Vec<icon_theme::IconTheme>, name: &str, dark: bool) -> Option<icon_theme::IconTheme> {
    if name.is_empty() || name == BUILT_IN_ICON_THEME {
        return None;
    }
    let mut matching: Vec<icon_theme::IconTheme> = themes.into_iter().filter(|theme| theme.name == name).collect();
    let position = matching.iter().position(|theme| theme.dark == dark).unwrap_or(0);
    (!matching.is_empty()).then(|| matching.swap_remove(position))
}

use std::sync::atomic::Ordering;

static ICON_THEME_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn set_icon_theme(name: &str, cx: &mut App) {
    let generation = ICON_THEME_GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let name = name.to_string();
    let dark = theme::is_dark(cx);
    cx.set_global(SetiChosen(name == BUILT_IN_ICON_THEME));
    cx.spawn(async move |cx| {
        let scanned = cx.background_executor().spawn(async move { scan_icon_themes() }).await;
        let _ = cx.update(|cx| {
            if ICON_THEME_GENERATION.load(Ordering::Relaxed) != generation {
                return;
            }
            let chosen = pick_by_name(scanned, &name, dark);
            cx.set_global(ActiveIconTheme(chosen.map(Arc::new)));
            cx.refresh_windows();
        });
    })
    .detach();
}

fn active_theme(cx: &App) -> Option<Arc<icon_theme::IconTheme>> {
    cx.try_global::<ActiveIconTheme>().and_then(|active| active.0.clone())
}

/// `svg()` draws a one-colour mask; icon themes are full colour, so they render as images from disk.
fn themed_svg(path: String, size: Pixels) -> AnyElement {
    let file = PathBuf::from(path.strip_prefix("disk:").unwrap_or(&path));
    img(file).size(size).flex_none().into_any_element()
}

pub(super) fn themed_file_icon(file_name: &str, cx: &App) -> Option<AnyElement> {
    let path = active_theme(cx)?.file_icon(file_name)?;
    Some(themed_svg(path, ui::kit::tokens::ICON))
}

pub(super) fn themed_folder_icon(folder_name: &str, open: bool, cx: &App) -> Option<AnyElement> {
    let path = active_theme(cx)?.folder_icon(folder_name, open)?;
    Some(themed_svg(path, ui::kit::tokens::ICON))
}

pub(super) fn themed_chevron(open: bool, cx: &App) -> Option<AnyElement> {
    let path = active_theme(cx)?.chevron(open)?;
    Some(themed_svg(path, ui::kit::tokens::ICON))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn test_empty_and_built_in_names_pick_nothing() {
        assert!(pick_by_name(Vec::new(), "", true).is_none());
        assert!(pick_by_name(Vec::new(), BUILT_IN_ICON_THEME, true).is_none());
        assert!(pick_by_name(Vec::new(), "Unknown", false).is_none());
    }
}
