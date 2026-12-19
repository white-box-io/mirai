//! Gallery pieces, one file per group.

pub mod buttons;
pub mod chat;
pub mod composer;
pub mod controls;
pub mod display;
pub mod mirai_kit;
pub mod old_kit;
pub mod overlays;
pub mod shell;
pub mod shell_sidebar;
pub mod team;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

/// Pieces side by side, wrapping when the box is narrow.
pub fn row() -> Div {
    h_flex().gap_2().items_center().justify_center().flex_wrap()
}

/// Pieces one under the other.
pub fn stack() -> Div {
    v_flex().gap_3().items_center()
}
