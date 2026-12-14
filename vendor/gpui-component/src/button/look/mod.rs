//! Mirai's button looks. Primary gets the gradient look; Danger and Warning get fixed OKLCH-picked colours
//! (readable text on every theme). Every other variant keeps the stock style.

mod shadows;
mod signal;
mod solid;

use gpui::{App, StatefulInteractiveElement, Styled};

use super::ButtonVariant;
use crate::ActiveTheme as _;

pub(crate) struct LookState {
    pub outline: bool,
    pub disabled: bool,
    pub selected: bool,
    pub focused: bool,
}

pub(crate) fn apply<E: Styled + StatefulInteractiveElement>(button: E, variant: &ButtonVariant, state: LookState, cx: &App) -> E {
    if state.outline || state.disabled || state.selected {
        return button;
    }
    let theme = cx.theme();
    match variant {
        ButtonVariant::Primary => solid::apply(button, theme.primary, theme.primary_hover, state.focused),
        ButtonVariant::Danger => signal::apply(button, &signal::DANGER, theme.is_dark()),
        ButtonVariant::Warning => signal::apply(button, &signal::WARNING, theme.is_dark()),
        ButtonVariant::Success => signal::apply(button, &signal::SUCCESS, theme.is_dark()),
        ButtonVariant::Info => signal::apply(button, &signal::INFO, theme.is_dark()),
        _ => button,
    }
}
