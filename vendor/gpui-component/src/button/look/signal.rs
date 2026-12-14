//! Signal buttons (Danger, Warning, Success, Info), soft tinted: a see-through fill of the signal colour, a
//! faint border of it, and text in a lighter (dark theme) or deeper (light theme) shade. Colours picked in OKLCH.

use gpui::{Hsla, Rgba, StatefulInteractiveElement, Styled, rgb};

pub(crate) struct SignalColors {
    /// The signal colour itself, used see-through for fill and border.
    base: u32,
    /// Text in dark themes, then light themes.
    text: [u32; 2],
}

/// Rose oklch(0.66 0.19 12). Text dark: oklch(0.82 0.10 12); light: oklch(0.50 0.17 12).
pub(crate) const DANGER: SignalColors = SignalColors { base: 0xEC5A7A, text: [0xFFA8B8, 0xB0284B] };

/// Marigold oklch(0.82 0.14 85). Text dark: oklch(0.88 0.11 88); light: oklch(0.52 0.10 75).
pub(crate) const WARNING: SignalColors = SignalColors { base: 0xF2BB3F, text: [0xF8D67E, 0x8A6208] };

/// Emerald oklch(0.74 0.15 162). Text dark: oklch(0.85 0.11 162); light: oklch(0.50 0.11 162).
pub(crate) const SUCCESS: SignalColors = SignalColors { base: 0x34C88F, text: [0x8CE6BF, 0x1B7A55] };

/// Sky oklch(0.72 0.12 235). Text dark: oklch(0.84 0.08 235); light: oklch(0.50 0.12 245).
pub(crate) const INFO: SignalColors = SignalColors { base: 0x4AAEE6, text: [0xA6D6F5, 0x1F5E9E] };

fn color(hex: u32) -> Hsla {
    let value: Rgba = rgb(hex);
    value.into()
}

pub(crate) fn apply<E: Styled + StatefulInteractiveElement>(button: E, colors: &SignalColors, dark: bool) -> E {
    let base = color(colors.base);
    let text = color(if dark { colors.text[0] } else { colors.text[1] });
    let (fill, fill_hover, fill_pressed) = if dark { (0.16, 0.24, 0.32) } else { (0.10, 0.16, 0.22) };
    button
        .bg(base.opacity(fill))
        .border_color(base.opacity(0.35))
        .text_color(text)
        .hover(move |style| style.bg(base.opacity(fill_hover)).border_color(base.opacity(0.5)).text_color(text))
        .active(move |style| style.bg(base.opacity(fill_pressed)).border_color(base.opacity(0.6)).text_color(text))
}
