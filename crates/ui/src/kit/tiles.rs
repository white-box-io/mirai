//! The shared add-drawer tile look: a padded, hoverable square that the chosen state marks with
//! a foreground border. Callers add their own icon, title and click handler.

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// A tile of the add drawer grid. Give it an id so hover works; add the contents and `on_click`.
pub fn drawer_tile(id: impl Into<ElementId>, chosen: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    v_flex()
        .id(id)
        .w_full()
        .px(px(18.))
        .py(px(18.))
        .gap(px(12.))
        .cursor_pointer()
        .border_1()
        .border_color(if chosen { theme.foreground } else { transparent_black() })
        .when(chosen, |tile| tile.bg(theme.secondary))
        .hover(|tile| tile.bg(theme.secondary))
}
