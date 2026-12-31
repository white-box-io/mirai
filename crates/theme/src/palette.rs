//! The v2 design's colours by role (`_Memory/design-v2/frames/main/styles.css`, `:root` and the menu, bezel and send
//! rules). Read them with `theme::palette(cx)`. Mirai v2 Dark has the frame's exact values and v2 Light its own set;
//! every other theme gets the same roles worked out from its own colours, so one component fits all themes.

use gpui_kit::component::theme::Theme;
use gpui_kit::{Global, Hsla, Rgba, black, white};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// `--bg`: recessed blocks inside a panel (an edit card, a code block).
    pub recess: Hsla,
    /// `--panel`: top bar, sidebar, editor, agent panel, status bar.
    pub panel: Hsla,
    /// `--raised`: the active tab, your message, a plain button.
    pub raised: Hsla,
    /// `--field`: text fields.
    pub field: Hsla,
    /// `--hover`.
    pub hover: Hsla,
    /// `--active`: the selected row.
    pub active: Hsla,
    /// `--line`: hairlines between panels.
    pub line: Hsla,
    /// `--line2`: the edge of raised things, small separators.
    pub line_strong: Hsla,
    /// `--t1`: what you came to read.
    pub text: Hsla,
    /// `--t2`: supporting text.
    pub text_soft: Hsla,
    /// `--t3`: metadata and resting icons.
    pub text_muted: Hsla,
    pub green: Hsla,
    pub amber: Hsla,
    pub red: Hsla,
    /// The one accent (`#5b8cff`): switches, focus, chosen levels.
    pub accent: Hsla,
    /// Text links (`.pop-link`).
    pub link: Hsla,
    /// Menus, popovers, pickers, dialogs.
    pub menu: Hsla,
    /// Hovered or current row in a menu.
    pub menu_hover: Hsla,
    /// Chosen row in a picker (`.pk-model.on`).
    pub menu_selected: Hsla,
    /// The 1 px ring around a menu, and lines inside it.
    pub menu_line: Hsla,
    /// The light along a menu's top edge.
    pub menu_shine: Hsla,
    pub menu_shadow: Hsla,
    /// Added and removed diff lines.
    pub added_fill: Hsla,
    pub removed_fill: Hsla,
    pub send_top: Hsla,
    pub send_bottom: Hsla,
    pub send_glow: Hsla,
    /// The message box's outer frame: a base gradient, then a glow from the bottom left and one from the top right.
    pub bezel_from: Hsla,
    pub bezel_to: Hsla,
    pub bezel_glow_start: Hsla,
    pub bezel_glow_end: Hsla,
    /// Folder, branch and "2 files changed" on the bezel.
    pub bezel_text: Hsla,
    pub bezel_hover: Hsla,
    pub composer_top: Hsla,
    pub composer_bottom: Hsla,
    pub composer_shine: Hsla,
    pub composer_edge: Hsla,
    pub composer_shadow: Hsla,
}

impl Global for Palette {}

fn hex(value: u32) -> Hsla {
    gpui_kit::rgb(value).into()
}

fn hex_alpha(value: u32, alpha: f32) -> Hsla {
    hex(value).opacity(alpha)
}

/// The colour `top` gives when painted over the opaque `base`.
fn over(base: Hsla, top: Hsla) -> Hsla {
    base.blend(top)
}

pub fn v2_dark() -> Palette {
    Palette {
        recess: hex(0x1d1e21),
        panel: hex(0x252629),
        raised: hex(0x2c2d31),
        field: hex(0x303136),
        hover: hex(0x303137),
        active: hex(0x35363c),
        line: hex(0x34353b),
        line_strong: hex(0x3b3c42),
        text: hex(0xf1f2f4),
        text_soft: hex(0xc3c5cb),
        text_muted: hex(0x9ea1ab),
        green: hex(0x6fcf8f),
        amber: hex(0xe9b45c),
        red: hex(0xef7b74),
        accent: hex(0x5b8cff),
        link: hex(0x8fb0ff),
        menu: hex(0x2b2d33),
        menu_hover: white().opacity(0.05),
        menu_selected: white().opacity(0.07),
        menu_line: white().opacity(0.06),
        menu_shine: white().opacity(0.08),
        menu_shadow: black().opacity(0.45),
        added_fill: hex_alpha(0x6fcf8f, 0.08),
        removed_fill: hex_alpha(0xef7b74, 0.08),
        send_top: hex(0x5b8cff),
        send_bottom: hex(0x3866e6),
        send_glow: hex_alpha(0x3866e6, 0.35),
        bezel_from: hex(0x1e3a6e),
        bezel_to: hex(0x2a3f78),
        bezel_glow_start: hex_alpha(0x468cff, 0.45),
        bezel_glow_end: hex_alpha(0x6eaaff, 0.35),
        bezel_text: white().opacity(0.8),
        bezel_hover: white().opacity(0.08),
        composer_top: hex(0x2f3340),
        composer_bottom: hex(0x262830),
        composer_shine: white().opacity(0.10),
        composer_edge: white().opacity(0.05),
        composer_shadow: black().opacity(0.30),
    }
}

/// The same structure in soft light grays, with the same blue. No pure white: the lightest wall is `#fbfbfc`.
pub fn v2_light() -> Palette {
    Palette {
        recess: hex(0xebecf0),
        panel: hex(0xf4f4f6),
        raised: hex(0xfbfbfc),
        field: hex(0xfbfbfc),
        // The owner's pick for every hovered row in light mode.
        hover: hex(0xf2f2f2),
        active: hex(0xe1e2e8),
        line: hex(0xdfe0e5),
        line_strong: hex(0xd2d4db),
        text: hex(0x1d1e22),
        text_soft: hex(0x3f4149),
        text_muted: hex(0x5d606a),
        green: hex(0x1a6e3d),
        amber: hex(0x835700),
        red: hex(0xb52f2b),
        accent: hex(0x3866e6),
        link: hex(0x2f5bd6),
        menu: hex(0xfbfbfc),
        menu_hover: hex(0xf2f2f2),
        menu_selected: black().opacity(0.065),
        menu_line: black().opacity(0.08),
        menu_shine: white().opacity(0.9),
        menu_shadow: hex_alpha(0x1d1e22, 0.18),
        added_fill: hex_alpha(0x1a6e3d, 0.09),
        removed_fill: hex_alpha(0xb52f2b, 0.08),
        send_top: hex(0x5b8cff),
        send_bottom: hex(0x3866e6),
        send_glow: hex_alpha(0x3866e6, 0.28),
        bezel_from: hex(0xc3d5fa),
        bezel_to: hex(0xd3defa),
        bezel_glow_start: hex_alpha(0x468cff, 0.30),
        bezel_glow_end: hex_alpha(0x6eaaff, 0.25),
        bezel_text: hex(0x2b3a5e),
        bezel_hover: white().opacity(0.4),
        composer_top: hex(0xfbfcfe),
        composer_bottom: hex(0xf5f6fa),
        composer_shine: white().opacity(0.9),
        composer_edge: hex_alpha(0x1d1e22, 0.06),
        composer_shadow: hex_alpha(0x1e3a6e, 0.14),
    }
}

/// The roles for any other theme, from its own colours.
pub fn derived(theme: &Theme) -> Palette {
    let base = if theme.mode.is_dark() { v2_dark() } else { v2_light() };
    let ink = theme.foreground;
    let panel = theme.background;
    let soft = Rgba::from(over(panel, ink.opacity(0.78))).into();
    Palette {
        recess: over(panel, black().opacity(if theme.mode.is_dark() { 0.18 } else { 0.035 })),
        panel,
        raised: over(panel, ink.opacity(0.05)),
        field: over(panel, ink.opacity(0.06)),
        hover: over(panel, ink.opacity(0.06)),
        active: over(panel, ink.opacity(0.09)),
        line: over(panel, ink.opacity(0.08)),
        line_strong: over(panel, ink.opacity(0.12)),
        text: ink,
        text_soft: soft,
        text_muted: theme.muted_foreground,
        green: theme.success,
        amber: theme.warning,
        red: theme.danger,
        link: theme.link,
        menu: theme.popover,
        menu_hover: ink.opacity(0.05),
        menu_selected: ink.opacity(0.08),
        menu_line: ink.opacity(0.08),
        added_fill: theme.success.opacity(0.09),
        removed_fill: theme.danger.opacity(0.09),
        ..base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Hsla) -> f32 {
        let rgba = Rgba::from(color);
        let linear = |channel: f32| if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) };
        0.2126 * linear(rgba.r) + 0.7152 * linear(rgba.g) + 0.0722 * linear(rgba.b)
    }

    fn contrast(first: Hsla, second: Hsla) -> f32 {
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[::core::prelude::v1::test]
    fn every_text_colour_reads_on_every_surface() {
        for palette in [v2_dark(), v2_light()] {
            for surface in [palette.recess, palette.panel, palette.raised, palette.hover, palette.menu] {
                for text in [palette.text, palette.text_soft, palette.text_muted] {
                    assert!(contrast(text, surface) >= 4.5, "{text:?} on {surface:?}: {}", contrast(text, surface));
                }
            }
        }
    }
}
