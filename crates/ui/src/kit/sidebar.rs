//! Synara sidebar rows (`sidebarMenuButtonVariants`): `flex w-full items-center gap-2 rounded-xl p-2 text-ui-lg
//! leading-snug hover:bg-sidebar-accent active:bg-sidebar-accent-active data-[active=true]:bg-sidebar-selected`,
//! sizes `default h-8 text-ui-lg`, `sm h-7 text-ui`. Section labels are quiet `text-ui text-muted-foreground`.
//! Uses the hover fade of `synara.rs` (120 ms).

use super::scale::radius_row;
use super::tokens::*;
use crate::synara::hover_fade;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SidebarRowSize {
    Default,
    Small,
}

pub fn sidebar_row(id: impl Into<SharedString>, size: SidebarRowSize, selected: bool, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    row_with_radius(id.into(), size, selected, radius_row(), window, cx)
}

/// The same row with sharp corners, also while hovered.
pub fn square_sidebar_row(id: impl Into<SharedString>, size: SidebarRowSize, selected: bool, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    row_with_radius(id.into(), size, selected, px(0.), window, cx)
}

fn row_with_radius(id: SharedString, size: SidebarRowSize, selected: bool, radius: Pixels, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let hover_layer = (!selected).then(|| hover_fade(id.clone(), row_hover(cx), radius, window, cx));
    let (height, text) = match size {
        SidebarRowSize::Default => (SIDEBAR_ROW_HEIGHT, text_ui_lg(cx)),
        SidebarRowSize::Small => (SIDEBAR_ROW_HEIGHT_SMALL, text_ui(cx)),
    };
    let selected_fill = sidebar_selected(cx);
    let text_color = cx.theme().sidebar_accent_foreground;
    h_flex()
        .id(id)
        .relative()
        .w_full()
        .h(height)
        .flex_none()
        .p(SIDEBAR_ROW_PADDING)
        .gap(SIDEBAR_ROW_GAP)
        .items_center()
        .overflow_hidden()
        .rounded(radius)
        .text_size(text)
        .line_height(relative(LEADING_SNUG))
        .cursor_pointer()
        .when(selected, move |row| row.bg(selected_fill).text_color(text_color))
        .children(hover_layer)
}

pub fn sidebar_section_label(label: impl Into<SharedString>, cx: &App) -> Div {
    div().px_2().text_size(text_ui(cx)).text_color(cx.theme().muted_foreground).child(label.into())
}
