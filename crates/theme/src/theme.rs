//! Mirai's look: Mirai v2 Dark / Light (the default, from `_Memory/design-v2`), its older Mirai Dark / Mirai Light (warm neutrals with a clay accent, hand-tuned in `assets/mirai.json`), Zed's "One" theme family (colors from Zed's `assets/themes/one/one.json`) and GitHub's
//! themes (from github-vscode-theme, MIT), mapped onto gpui-kit's theme keys in `assets/*.json`.

use gpui_kit::component::theme::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, px};

mod corners;
pub use corners::{corner_base, corner_radius, set_corner_base};
mod palette;
pub use palette::Palette;
mod synara_roles;
pub use synara_roles::SynaraRoles;
mod user_themes;
mod vscode_themes;
pub use vscode_themes::load_vscode_extension_themes;
mod zed_theme;

/// Families with both a dark and a light theme.
/// Mirai's own pair is hand-tuned: milk white, soft gray and white with a clay accent, no blue tint.
/// Synara is the Synara app's neutral look (built by `make_synara_theme.py`).
const THEME_FAMILIES: [&str; 7] = [
    include_str!("../assets/mirai_v2.json"),
    include_str!("../assets/quite.json"),
    include_str!("../assets/synara.json"),
    include_str!("../assets/synara_themes.json"),
    include_str!("../assets/mirai.json"),
    include_str!("../assets/one.json"),
    include_str!("../assets/github.json"),
];
/// Single themes: cPanel Chrome (light, the cPanel File Manager editor's colors).
const SINGLE_THEMES: [&str; 1] = [include_str!("../assets/cpanel.json")];
pub const DARK_THEME: &str = "Mirai v2 Dark";
pub const LIGHT_THEME: &str = "Mirai v2 Light";

/// Shared sizes, from the v2 frames where they show the part.
pub mod sizes {
    use gpui_kit::{Pixels, px};

    pub const TITLE_BAR_HEIGHT: Pixels = px(36.);
    pub const STATUS_BAR_HEIGHT: Pixels = px(28.);
    pub const SIDEBAR_WIDTH: Pixels = px(292.);
    pub const CLAUDE_PANEL_WIDTH: Pixels = px(420.);
    pub const ROW_HEIGHT: Pixels = px(28.);
    pub const TAB_BAR_HEIGHT: Pixels = px(38.);
    pub const PROJECT_PANEL_WIDTH: Pixels = px(292.);
    pub const PANEL_HEADER_HEIGHT: Pixels = px(32.);
    /// The thread's right panel: thread details.
    pub const THREAD_SIDE_PANEL_WIDTH: Pixels = px(280.);
    /// Reading width of chat and rendered markdown.
    pub const READING_WIDTH: Pixels = px(880.);
    pub const TREE_INDENT: Pixels = px(16.);
    pub const MENU_MIN_WIDTH: Pixels = px(200.);
    pub const MENU_MAX_HEIGHT: Pixels = px(360.);
    pub const SETTINGS_NAV_WIDTH: Pixels = px(200.);
    pub const SETTINGS_CONTENT_WIDTH: Pixels = px(720.);
}

/// Onest for the UI and JetBrains Mono for code (both OFL, bundled). Onest Regular is cut at weight 450, the design's
/// normal text weight (`scripts/make_fonts.py`).
const FONTS: [&[u8]; 8] = [
    include_bytes!("../../../assets/fonts/Onest-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Onest-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Onest-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/Onest-Bold.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Italic.ttf"),
];
pub const UI_FONT: &str = "Onest";
pub const CODE_FONT: &str = "JetBrains Mono";
/// Editor text size until one is chosen in Settings: 15, like the owner's VS Code.
pub const CODE_FONT_SIZE: f32 = 15.;
/// Editor line height as a multiple of the text size: 1.4, 21 px at 15, like the owner's VS Code.
pub const CODE_LINE_HEIGHT: f32 = 1.4;

/// Themes change colours only; these never come from a theme file.
const BASE_FONT_SIZE: f32 = 13.;
const BASE_MONO_FONT_SIZE: f32 = 12.;

/// Registers every theme family and switches to the chosen dark/light pair. Call once after `gpui_kit::init`.
/// Empty or unknown names fall back to Mirai v2 Dark / Light.
pub fn init(dark: bool, dark_name: &str, light_name: &str, cx: &mut App) {
    if let Err(error) = cx.text_system().add_fonts(FONTS.iter().map(|font| std::borrow::Cow::Borrowed(*font)).collect()) {
        eprintln!("mirai: could not load the bundled fonts: {error:#}");
    }
    for family in THEME_FAMILIES.iter().chain(SINGLE_THEMES.iter()) {
        if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(family) {
            eprintln!("mirai: theme file is broken: {error:#}");
        }
    }
    user_themes::load_user_themes(cx);
    vscode_themes::load_installed_vscode_themes(cx);
    set_theme_names(dark_name, light_name, cx);
    set_dark(dark, cx);
}

/// Theme names for one mode, sorted with Mirai's own theme first.
pub fn theme_names(dark: bool, cx: &App) -> Vec<String> {
    let mut names: Vec<String> = ThemeRegistry::global(cx).themes().iter().filter(|(_, config)| config.mode.is_dark() == dark).map(|(name, _)| name.to_string()).collect();
    names.sort_by_key(|name| (!name.starts_with("Mirai v2"), !name.starts_with("Mirai "), name.clone()));
    names
}

/// Which themes dark and light mode use. Call `set_dark` after it to repaint.
pub fn set_theme_names(dark_name: &str, light_name: &str, cx: &mut App) {
    let themes = ThemeRegistry::global(cx).themes();
    let pick = |name: &str, fallback: &str| themes.get(name).or_else(|| themes.get(fallback)).cloned();
    let (Some(dark_theme), Some(light_theme)) = (pick(dark_name, DARK_THEME), pick(light_name, LIGHT_THEME)) else { return };
    let theme = Theme::global_mut(cx);
    theme.dark_theme = dark_theme;
    theme.light_theme = light_theme;
}

pub fn set_dark(dark: bool, cx: &mut App) {
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    let theme = Theme::global_mut(cx);
    let config = if dark { theme.dark_theme.clone() } else { theme.light_theme.clone() };
    theme.font_family = UI_FONT.into();
    theme.font_size = px(BASE_FONT_SIZE);
    theme.mono_font_family = CODE_FONT.into();
    theme.mono_font_size = px(BASE_MONO_FONT_SIZE);
    corners::apply(theme);
    let is_v2 = config.name.starts_with("Mirai v2");
    if dark && !is_v2 {
        // Dark themes draw input and checkbox borders and the off switch too close to the background.
        let input = theme.muted_foreground.opacity(0.45);
        let switch = theme.muted_foreground.opacity(0.4);
        theme.input = input;
        theme.switch = switch;
        theme.tokens.input = input.into();
        theme.tokens.switch = switch.into();
    }
    let palette = match (is_v2, dark) {
        (true, true) => palette::v2_dark(),
        (true, false) => palette::v2_light(),
        (false, _) => palette::derived(theme),
    };
    let roles = if is_v2 {
        synara_roles::from_palette(&palette)
    } else if config.name.starts_with("Synara") {
        if dark { synara_roles::synara_dark() } else { synara_roles::synara_light() }
    } else {
        synara_roles::derived_roles(theme.foreground, theme.link, dark)
    };
    Theme::sync_base(cx);
    cx.set_global(roles);
    cx.set_global(palette);
    cx.refresh_windows();
}

/// Synara's colour roles for the active theme. Set by `init` / `set_dark`.
pub fn synara_roles(cx: &App) -> SynaraRoles {
    *cx.global::<SynaraRoles>()
}

/// The v2 design's colours for the active theme. Set by `init` / `set_dark`.
pub fn palette(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

pub fn is_dark(cx: &App) -> bool {
    Theme::global(cx).mode.is_dark()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::theme::ThemeSet;

    #[::core::prelude::v1::test]
    fn every_theme_family_parses_with_both_modes() {
        for family in THEME_FAMILIES {
            let set: ThemeSet = serde_json::from_str(family).expect("theme file parses");
            assert!(set.themes.iter().any(|theme| theme.mode.is_dark()));
            assert!(set.themes.iter().any(|theme| !theme.mode.is_dark()));
        }
    }

    #[::core::prelude::v1::test]
    fn single_themes_parse() {
        for single in SINGLE_THEMES {
            let set: ThemeSet = serde_json::from_str(single).expect("theme file parses");
            assert!(!set.themes.is_empty());
        }
    }
}
