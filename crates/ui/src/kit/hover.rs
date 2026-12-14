//! One place for "this thing is clickable": pointer cursor plus the kit's hover fill.

use super::tokens::*;
use gpui_kit::*;

/// Pointer cursor and the secondary hover fill, for icon buttons, chips and tabs that have no fill of their own.
pub trait ClickableHover: StatefulInteractiveElement + Styled + Sized {
    fn clickable_hover(self, cx: &App) -> Self {
        let fill = secondary_fill_hover(cx);
        self.cursor_pointer().hover(move |style| style.bg(fill))
    }

    /// Pointer cursor and the list row hover fill, for rows and tabs on a plain background.
    fn clickable_row(self, cx: &App) -> Self {
        let fill = row_hover(cx);
        self.cursor_pointer().hover(move |style| style.bg(fill))
    }
}

impl<T: StatefulInteractiveElement + Styled + Sized> ClickableHover for T {}
