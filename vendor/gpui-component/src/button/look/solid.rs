//! Filled buttons (Primary, Danger, Warning, Success, Info): square corners, a soft top-to-bottom gradient
//! from the variant's colour, a thin light line along the top edge, a small glow below, a wide soft ring
//! when focused, and a flat, slightly darker face while pressed.

use gpui::{StatefulInteractiveElement, Hsla, Styled, linear_color_stop, linear_gradient, px};

use super::shadows::{focus_ring, soft_glow, top_highlight};
use crate::Colorize as _;

fn gradient_from(base: Hsla) -> gpui::Background {
    linear_gradient(180., linear_color_stop(base.lighten(0.12), 0.), linear_color_stop(base, 1.))
}

pub(crate) fn apply<E: Styled + StatefulInteractiveElement>(button: E, base: Hsla, hover: Hsla, focused: bool) -> E {
    let mut shadows = vec![top_highlight(0.2), soft_glow(base, 0.25)];
    if focused {
        shadows.push(focus_ring(base));
    }
    button
        .rounded(px(0.))
        .border_color(base)
        .bg(gradient_from(base))
        .shadow(shadows)
        .hover(move |style| style.bg(gradient_from(hover)))
        .active(move |style| style.bg(hover.darken(0.06)))
}
