//! Synara's colour roles that gpui-kit's theme has no field for.
//! Formulas are Synara's `buildLightDerivedTokens` / `buildDarkDerivedTokens` (apps/web/src/theme/theme.logic.ts)
//! at the default contrast 0, which normalizes to -0.525 (light, baseline 45) and -0.7 (dark, baseline 60).
//!
//! Synara Light (ink #0d0d0d, accent #c74614):
//!   accent / border_focus  rgb(199, 70, 20)        foreground_secondary  ink 59.75%
//!   border_light           ink 5.95%               button_secondary / sidebar_selected / sidebar_hover  ink 3%
//!   elevated_secondary     ink 4%
//! Synara Dark (ink #fcfcfc, accent #f2612d):
//!   accent / border_focus  rgb(245, 128, 86)       foreground_secondary  ink 58%
//!   border_light           ink 4.6%                button_secondary / sidebar_selected  ink 2.6%
//!   button_secondary_hover / sidebar_hover  ink 3.9%   elevated_secondary  ink 0.6%

use crate::palette::Palette;
use gpui_kit::{Global, Hsla, Rgba};

const LIGHT_CONTRAST: f32 = -0.525;
const DARK_CONTRAST: f32 = -0.7;

const LIGHT_INK: [u8; 3] = [0x0d, 0x0d, 0x0d];
const LIGHT_ACCENT: [u8; 3] = [0xc7, 0x46, 0x14];
const DARK_INK: [u8; 3] = [0xfc, 0xfc, 0xfc];
const DARK_ACCENT: [u8; 3] = [0xf2, 0x61, 0x2d];

#[derive(Clone, Copy)]
pub struct SynaraRoles {
    /// `--color-text-accent`: checked switch, links, accent text.
    pub accent: Hsla,
    /// `--color-text-foreground-secondary`.
    pub foreground_secondary: Hsla,
    /// `--color-background-button-secondary`: soft pressed / selected fill.
    pub button_secondary: Hsla,
    /// `--color-background-button-secondary-hover`.
    pub button_secondary_hover: Hsla,
    /// `--color-border`: default hairline (ink 6.9% light, 7.2% dark).
    pub border: Hsla,
    /// `--color-border-focus`: focus ring colour.
    pub border_focus: Hsla,
    /// `--color-border-light`: chip and dividing hairlines.
    pub border_light: Hsla,
    /// `--sidebar-selected` (the user-message grey, same as `button_secondary`).
    pub sidebar_selected: Hsla,
    /// `--sidebar-accent`: hovered sidebar row (same as `button_secondary_hover`).
    pub sidebar_hover: Hsla,
    /// `--color-background-elevated-secondary` / `--muted`: soft surface fill.
    pub elevated_secondary: Hsla,
}

impl Global for SynaraRoles {}

fn byte(value: u8) -> f32 {
    value as f32 / 255.
}

fn opaque(rgb: [u8; 3]) -> Hsla {
    Rgba { r: byte(rgb[0]), g: byte(rgb[1]), b: byte(rgb[2]), a: 1. }.into()
}

fn ink_alpha(ink: [u8; 3], alpha: f32) -> Hsla {
    Rgba { r: byte(ink[0]), g: byte(ink[1]), b: byte(ink[2]), a: alpha }.into()
}

/// Synara's focus mix: accent moved toward white by 0.195 (dark only).
fn lighten_accent(accent: [u8; 3]) -> [u8; 3] {
    let amount = 0.3 + DARK_CONTRAST * 0.15;
    accent.map(|channel| (channel as f32 + (255. - channel as f32) * amount).round() as u8)
}

fn light_roles(ink: [u8; 3], accent: [u8; 3]) -> SynaraRoles {
    let c = LIGHT_CONTRAST;
    SynaraRoles {
        accent: opaque(accent),
        foreground_secondary: ink_alpha(ink, 0.65 + c * 0.1),
        button_secondary: ink_alpha(ink, 0.03),
        button_secondary_hover: ink_alpha(ink, 0.03),
        border: ink_alpha(ink, 0.09 + c * 0.04),
        border_focus: opaque(accent),
        border_light: ink_alpha(ink, 0.07 + c * 0.02),
        sidebar_selected: ink_alpha(ink, 0.03),
        sidebar_hover: ink_alpha(ink, 0.03),
        elevated_secondary: ink_alpha(ink, 0.04),
    }
}

fn dark_roles(ink: [u8; 3], accent: [u8; 3]) -> SynaraRoles {
    let c = DARK_CONTRAST;
    let focus = opaque(lighten_accent(accent));
    SynaraRoles {
        accent: focus,
        foreground_secondary: ink_alpha(ink, 0.65 + c * 0.1),
        button_secondary: ink_alpha(ink, 0.04 + c * 0.02),
        button_secondary_hover: ink_alpha(ink, 0.06 + c * 0.03),
        border: ink_alpha(ink, 0.1 + c * 0.04),
        border_focus: focus,
        border_light: ink_alpha(ink, 0.06 + c * 0.02),
        sidebar_selected: ink_alpha(ink, 0.04 + c * 0.02),
        sidebar_hover: ink_alpha(ink, 0.06 + c * 0.03),
        elevated_secondary: ink_alpha(ink, 0.02 + c * 0.02),
    }
}

pub fn synara_light() -> SynaraRoles {
    light_roles(LIGHT_INK, LIGHT_ACCENT)
}

pub fn synara_dark() -> SynaraRoles {
    dark_roles(DARK_INK, DARK_ACCENT)
}

/// Mirai v2: the roles are the palette's own colours.
pub fn from_palette(palette: &Palette) -> SynaraRoles {
    SynaraRoles {
        accent: palette.accent,
        foreground_secondary: palette.text_soft,
        button_secondary: palette.raised,
        button_secondary_hover: palette.hover,
        border: palette.line,
        border_focus: palette.accent,
        border_light: palette.line,
        sidebar_selected: palette.active,
        sidebar_hover: palette.hover,
        elevated_secondary: palette.raised,
    }
}

/// Other themes: the same formulas on that theme's own text and link colours.
pub fn derived_roles(foreground: Hsla, link: Hsla, dark: bool) -> SynaraRoles {
    let to_bytes = |color: Hsla| {
        let rgba: Rgba = color.into();
        [rgba.r, rgba.g, rgba.b].map(|channel| (channel * 255.).round() as u8)
    };
    let (ink, accent) = (to_bytes(foreground), to_bytes(link));
    if dark { dark_roles(ink, accent) } else { light_roles(ink, accent) }
}
