//! Synara design tokens as named values. Tailwind v4 spacing unit is 0.25rem = 4 px.
//! Font sizes follow `apps/web/src/lib/appTypography.ts` (base 13 px, Synara theme font size).
//! Colour roles read the active theme, so Synara Light and Dark both work.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// Tailwind spacing: `space(2.5)` is `p-2.5` = 10 px.
pub fn space(units: f32) -> Pixels {
    px(units * 4.)
}

pub const ONE_PX: Pixels = px(1.);

/// Corner radii grow from one base set in Settings → Appearance (Corners and `ui.radius`).
/// At base 0 (Sharp) they are today's look: Synara's spacing, type and colour, but small corners.
/// Each radius is `base * multiplier`, never below the value it has at Sharp.
static CORNER_BASE_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Base radius in px for a Corners choice ("sharp", "soft", "round"), unless `radius_override` (px, above 0) is set.
pub fn corner_base_px(corners: &str, radius_override: Option<f32>) -> f32 {
    if let Some(radius) = radius_override.filter(|radius| *radius > 0.) {
        return radius.min(MAX_CORNER_BASE);
    }
    match corners {
        "soft" => 4.,
        "round" => 8.,
        _ => 0.,
    }
}

const MAX_CORNER_BASE: f32 = 24.;

pub fn set_corner_base(base_px: f32) {
    CORNER_BASE_BITS.store(base_px.clamp(0., MAX_CORNER_BASE).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub fn corner_base() -> f32 {
    f32::from_bits(CORNER_BASE_BITS.load(std::sync::atomic::Ordering::Relaxed))
}

/// `base * multiplier` in px, at least `at_sharp`.
pub fn scaled_radius(base_px: f32, multiplier: f32, at_sharp: f32) -> f32 {
    (base_px * multiplier).max(at_sharp)
}

fn radius(multiplier: f32, at_sharp: f32) -> Pixels {
    px(scaled_radius(corner_base(), multiplier, at_sharp))
}

pub fn radius_sm() -> Pixels {
    radius(1., 0.)
}
pub fn radius_md() -> Pixels {
    radius(1., 3.)
}
pub fn radius_lg() -> Pixels {
    radius(1.5, 0.)
}
pub fn radius_xl() -> Pixels {
    radius(2., 0.)
}
/// Modal, composer and the larger cards: 6 px at Sharp.
pub fn radius_2xl() -> Pixels {
    radius(1.5, 6.)
}
pub fn radius_3xl() -> Pixels {
    radius(1.5, 6.)
}
/// Tailwind `rounded-[.25rem]`: checkbox and small badge.
pub fn radius_xs() -> Pixels {
    radius(0.5, 0.)
}
/// Buttons are square-cornered at Sharp (user, 2026-12-05).
pub fn button_radius() -> Pixels {
    radius(1., 0.)
}
/// Picker panel and its options.
pub fn radius_picker_panel() -> Pixels {
    radius(1., 0.)
}
pub fn radius_picker_option() -> Pixels {
    radius(1., 3.)
}

pub const DISABLED_OPACITY: f32 = 0.64;

/// `text-ui`: the base size (13 px).
pub fn text_ui(cx: &App) -> Pixels {
    cx.theme().font_size
}

/// `text-ui-lg`: base * 1.08 (14 px).
pub fn text_ui_lg(cx: &App) -> Pixels {
    (cx.theme().font_size * 1.08).round().max(cx.theme().font_size)
}

/// `text-ui-xl`: ui-lg * 1.3 (18 px).
pub fn text_ui_xl(cx: &App) -> Pixels {
    text_ui_lg(cx) * 1.3
}

/// `text-ui-sm`: base * 0.92, at least 10 px (12 px).
pub fn text_ui_sm(cx: &App) -> Pixels {
    (cx.theme().font_size * 0.92).round().max(px(10.))
}

/// `text-ui-xs`: base * 0.84, at least 10 px (11 px).
pub fn text_ui_xs(cx: &App) -> Pixels {
    (cx.theme().font_size * 0.84).round().max(px(10.))
}

/// `text-ui-2xs`: base * 0.76, at least 9 px (10 px).
pub fn text_ui_2xs(cx: &App) -> Pixels {
    (cx.theme().font_size * 0.76).round().max(px(9.))
}

/// `text-ui-timestamp`: base * 0.72, at least 8 px (9 px).
pub fn text_ui_timestamp(cx: &App) -> Pixels {
    (cx.theme().font_size * 0.72).round().max(px(8.))
}

/// Tailwind `text-lg` (dialog title): 18 px with `leading-tight` 1.25.
pub const TEXT_LG: Pixels = px(18.);
pub const LEADING_TIGHT: f32 = 1.25;
pub const LEADING_SNUG: f32 = 1.375;

/// Icon sizes: `size-3`, `size-3.5`, `size-4`, `size-4.5`.
pub const ICON_12: Pixels = px(12.);
pub const ICON_14: Pixels = px(14.);
pub const ICON_16: Pixels = px(16.);
pub const ICON_18: Pixels = px(18.);
pub const ICON: Pixels = px(18.);
pub const ICON_OPACITY: f32 = 0.8;

/// Colour roles. Roles gpui-kit's theme has no field for come from `theme::synara_roles`.
pub fn foreground(cx: &App) -> Hsla {
    cx.theme().foreground
}

/// `--color-text-foreground-secondary`.
pub fn foreground_secondary(cx: &App) -> Hsla {
    theme::synara_roles(cx).foreground_secondary
}

/// `--color-text-accent`: checked switch, links.
pub fn accent(cx: &App) -> Hsla {
    theme::synara_roles(cx).accent
}

/// `--color-border-focus`: focus ring.
pub fn border_focus(cx: &App) -> Hsla {
    theme::synara_roles(cx).border_focus
}

/// `--color-border-light`: chip and divider hairline.
pub fn border_light(cx: &App) -> Hsla {
    theme::synara_roles(cx).border_light
}

/// `--color-border`.
pub fn border(cx: &App) -> Hsla {
    theme::synara_roles(cx).border
}

pub fn background(cx: &App) -> Hsla {
    cx.theme().background
}

pub fn surface(cx: &App) -> Hsla {
    cx.theme().popover
}

/// `--color-background-button-secondary`.
pub fn secondary_fill(cx: &App) -> Hsla {
    theme::synara_roles(cx).button_secondary
}

/// `--color-background-button-secondary-hover`.
pub fn secondary_fill_hover(cx: &App) -> Hsla {
    theme::synara_roles(cx).button_secondary_hover
}

/// `--color-background-elevated-secondary`: soft surface fill.
pub fn muted_fill(cx: &App) -> Hsla {
    theme::synara_roles(cx).elevated_secondary
}

/// Selected sidebar row (`--sidebar-selected`).
pub fn sidebar_selected(cx: &App) -> Hsla {
    theme::synara_roles(cx).sidebar_selected
}

/// Hovered sidebar row and menu option highlight (`--sidebar-accent`).
pub fn row_hover(cx: &App) -> Hsla {
    theme::synara_roles(cx).sidebar_hover
}

pub fn is_dark(cx: &App) -> bool {
    cx.theme().mode.is_dark()
}

/// `dark:bg-input/32`: text field fill in dark mode, plain background in light.
pub fn field_fill(cx: &App) -> Hsla {
    if is_dark(cx) { cx.theme().input.opacity(0.32) } else { cx.theme().background }
}

pub fn placeholder(cx: &App) -> Hsla {
    cx.theme().muted_foreground.opacity(0.72)
}

/// `focus-visible:border-foreground/30` on fields.
pub fn field_focus_border(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.30)
}

/// `border-destructive/30` on an invalid field.
pub fn field_invalid_border(cx: &App) -> Hsla {
    cx.theme().danger.opacity(0.30)
}

fn solid_shadow(color: Hsla, offset_y: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.), px(offset_y)), blur_radius: px(blur), spread_radius: px(spread), inset: false }
}

/// `focus-visible:ring-2 ring-offset-1`: 1 px gap in the background colour, then a 2 px ring.
pub fn focus_ring_shadows(cx: &App) -> Vec<BoxShadow> {
    focus_ring_flush_shadows(cx)
}

/// `ring-2` without an offset gap (`ring-offset-0` variants).
pub fn focus_ring_flush_shadows(cx: &App) -> Vec<BoxShadow> {
    vec![solid_shadow(border_focus(cx), 0., 0., 2.)]
}

/// Tailwind `shadow-xl`.
pub fn shadow_xl() -> Vec<BoxShadow> {
    vec![solid_shadow(black().opacity(0.1), 20., 25., -5.), solid_shadow(black().opacity(0.1), 8., 10., -6.)]
}

/// Tailwind `shadow-sm`.
pub fn shadow_sm() -> Vec<BoxShadow> {
    vec![solid_shadow(black().opacity(0.1), 1., 3., 0.), solid_shadow(black().opacity(0.1), 1., 2., -1.)]
}

/// `COMPOSER_SURFACE_SHADOW_CLASS_NAME`: soft shadow of the composer shell and pickers.
pub fn composer_surface_shadow(cx: &App) -> Vec<BoxShadow> {
    if is_dark(cx) {
        vec![solid_shadow(black().opacity(0.30), 6., 24., -10.)]
    } else {
        vec![solid_shadow(cx.theme().foreground.opacity(0.07), 4., 18., -6.)]
    }
}

/// Dialog popup shadow: `0_16px_50px_-12px` at 34% (light) or 70% (dark) black.
pub fn dialog_shadow(cx: &App) -> Vec<BoxShadow> {
    vec![solid_shadow(black().opacity(if is_dark(cx) { 0.7 } else { 0.34 }), 16., 50., -12.)]
}

/// Picker option density: the `--picker-*` variables in `index.css`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PickerDensity {
    Normal,
    Small,
}

pub struct PickerMetrics {
    pub body_padding: Pixels,
    pub option_min_height: Pixels,
    pub option_padding_x: Pixels,
    pub option_padding_y: Pixels,
    pub option_gap: Pixels,
    pub option_icon: Pixels,
    pub section_padding_y: Pixels,
    pub separator_margin_y: Pixels,
    pub separator_margin_x: Pixels,
    pub chevron_size: Pixels,
}

pub fn picker_metrics(density: PickerDensity) -> PickerMetrics {
    match density {
        PickerDensity::Normal => PickerMetrics {
            body_padding: px(4.),
            option_min_height: px(26.),
            option_padding_x: px(8.),
            option_padding_y: px(1.),
            option_gap: px(8.),
            option_icon: px(18.),
            section_padding_y: px(6.),
            separator_margin_y: px(4.),
            separator_margin_x: px(8.),
            chevron_size: px(16.),
        },
        PickerDensity::Small => PickerMetrics {
            body_padding: px(3.),
            option_min_height: px(24.),
            option_padding_x: px(8.),
            option_padding_y: px(1.),
            option_gap: px(7.),
            option_icon: px(12.),
            section_padding_y: px(5.),
            separator_margin_y: px(3.),
            separator_margin_x: px(7.),
            chevron_size: px(12.),
        },
    }
}

/// Sidebar: `sidebarMenuButtonVariants` and `gap-0.5` / `gap-3` lists.
pub const SIDEBAR_ROW_HEIGHT: Pixels = px(32.);
pub const SIDEBAR_ROW_HEIGHT_SMALL: Pixels = px(28.);
pub const SIDEBAR_ROW_PADDING: Pixels = px(8.);
pub const SIDEBAR_ROW_GAP: Pixels = px(8.);

/// Scroll area: thumb `w-1.5` (6 px) inside a `m-1` (4 px) margin.
pub const SCROLLBAR_THUMB: Pixels = px(6.);
pub const SCROLLBAR_MARGIN: Pixels = px(4.);

/// Dialog: `max-w-lg`, header and footer paddings.
pub const DIALOG_MAX_WIDTH: Pixels = px(512.);

/// Composer chip and capsule: `h-8 sm:h-7 px-2.5`.
pub const CHIP_HEIGHT: Pixels = px(28.);
pub const CHIP_PADDING_X: Pixels = px(10.);
pub const CHIP_GAP: Pixels = px(6.);

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn sharp_keeps_todays_radii() {
        assert_eq!(scaled_radius(corner_base_px("sharp", None), 1., 3.), 3.);
        assert_eq!(scaled_radius(0., 1.5, 6.), 6.);
        assert_eq!(scaled_radius(0., 2., 0.), 0.);
    }

    #[::core::prelude::v1::test]
    fn soft_and_round_scale_from_one_base() {
        assert_eq!(corner_base_px("soft", None), 4.);
        assert_eq!(corner_base_px("round", None), 8.);
        assert_eq!(scaled_radius(8., 2., 0.), 16.);
        assert_eq!(scaled_radius(4., 1.5, 6.), 6.);
        assert_eq!(scaled_radius(8., 1.5, 6.), 12.);
    }

    #[::core::prelude::v1::test]
    fn radius_override_wins_and_zero_follows_corners() {
        assert_eq!(corner_base_px("soft", Some(10.)), 10.);
        assert_eq!(corner_base_px("soft", Some(0.)), 4.);
        assert_eq!(corner_base_px("round", Some(500.)), MAX_CORNER_BASE);
    }
}
