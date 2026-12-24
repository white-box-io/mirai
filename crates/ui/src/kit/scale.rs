//! The named type scale and corner roles every screen should use instead of literal sizes.
//! Type follows the macOS text styles (body 13 px) and grows with the font size set in Settings.
//! Corners (user, 2026-12-24): sidebar rows and fields are fixed at 8 px whatever the Corners setting says;
//! the composer keeps the radius it already had; everything else follows the Corners setting.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use super::tokens::radius_2xl;

/// Base size the ratios below are written against.
const BODY_PX: f32 = 13.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeStyle {
    /// 11 px: timestamps, counts, hints.
    Caption,
    /// 12 px: secondary lines, chips, menu notes.
    Small,
    /// 13 px: the default for text.
    Body,
    /// 15 px: page and panel titles.
    Title,
    /// 17 px: section headings in large views.
    Heading,
    /// 22 px: the one big line of an empty state or welcome page.
    Display,
}

impl TypeStyle {
    /// Size at the 13 px body size.
    pub const fn base_px(self) -> f32 {
        match self {
            TypeStyle::Caption => 11.,
            TypeStyle::Small => 12.,
            TypeStyle::Body => 13.,
            TypeStyle::Title => 15.,
            TypeStyle::Heading => 17.,
            TypeStyle::Display => 22.,
        }
    }

    /// Line height as a multiple of the size: roomy for small text, tight for big lines.
    pub const fn leading(self) -> f32 {
        match self {
            TypeStyle::Caption | TypeStyle::Small => 1.4,
            TypeStyle::Body => 1.45,
            TypeStyle::Title => 1.35,
            TypeStyle::Heading => 1.3,
            TypeStyle::Display => 1.2,
        }
    }

    /// Size for a body size other than 13 px, rounded to whole pixels, never below 9 px.
    pub fn px_for_body(self, body_px: f32) -> f32 {
        (self.base_px() * body_px / BODY_PX).round().max(9.)
    }

    pub fn size(self, cx: &App) -> Pixels {
        (cx.theme().font_size * (self.base_px() / BODY_PX)).round().max(px(9.))
    }
}

/// Sets size and line height on any element that takes text styles.
pub fn type_style<E: Styled>(element: E, style: TypeStyle, cx: &App) -> E {
    element.text_size(style.size(cx)).line_height(relative(style.leading()))
}

/// Sidebar rows in both windows: always 8 px.
pub const ROW_RADIUS: Pixels = px(8.);
/// Text fields, search boxes, dropdown triggers: always 8 px.
pub const FIELD_RADIUS: Pixels = px(8.);

pub fn radius_row() -> Pixels {
    ROW_RADIUS
}

pub fn radius_field() -> Pixels {
    FIELD_RADIUS
}

/// The composer shell: the same radius it had before the scale existed.
pub fn radius_composer() -> Pixels {
    radius_2xl()
}

/// Square on purpose (cards, panels, tabs under the user's square-corners rule).
pub fn radius_none() -> Pixels {
    px(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn scale_matches_the_named_sizes_at_body_13() {
        let sizes: Vec<f32> = [TypeStyle::Caption, TypeStyle::Small, TypeStyle::Body, TypeStyle::Title, TypeStyle::Heading, TypeStyle::Display].iter().map(|style| style.px_for_body(13.)).collect();
        assert_eq!(sizes, vec![11., 12., 13., 15., 17., 22.]);
    }

    #[::core::prelude::v1::test]
    fn scale_follows_a_bigger_body_size() {
        assert_eq!(TypeStyle::Body.px_for_body(15.), 15.);
        assert_eq!(TypeStyle::Display.px_for_body(15.), 25.);
        assert_eq!(TypeStyle::Caption.px_for_body(15.), 13.);
    }

    #[::core::prelude::v1::test]
    fn small_body_sizes_never_go_below_nine() {
        assert_eq!(TypeStyle::Caption.px_for_body(8.), 9.);
    }

    #[::core::prelude::v1::test]
    fn rows_and_fields_stay_at_eight() {
        assert_eq!(radius_row(), px(8.));
        assert_eq!(radius_field(), px(8.));
    }
}
