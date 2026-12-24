//! Top bar, like Zed's: brand, menu button, project items, running status and the dock toggle.

use crate::kit::tokens;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, TitleBar, h_flex};
use gpui_kit::*;

pub const TITLE_BAR_HEIGHT: Pixels = px(38.);

/// The bar itself; put one `h_flex` row inside.
pub fn title_bar_frame(row: impl IntoElement, cx: &App) -> TitleBar {
    TitleBar::new().pl(px(0.)).h(TITLE_BAR_HEIGHT).border_b_0().bg(crate::synara::shell_bg(cx)).text_size(crate::synara::ui_size(cx)).child(row)
}

/// The row inside the bar.
pub fn title_bar_row() -> Div {
    h_flex().size_full().items_center().gap_1()
}

pub fn menu_toggle_button(cx: &App) -> Button {
    Button::new("app-menu-toggle").ghost().with_size(px(32.)).icon(crate::mirai_icon("menu").text_color(cx.theme().muted_foreground)).rounded(tokens::button_radius()).tooltip("Menu")
}

/// The menu button centred in the activity strip's width, when the brand block is hidden.
pub fn menu_toggle_slot(button: Button, activity_bar_width: Pixels) -> Div {
    h_flex().w(activity_bar_width).flex_none().justify_center().child(button)
}

/// Logo and name over the activity strip and the sidebar. `mark` is the logo element.
pub fn brand_block(width: Pixels, mark: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .w(width)
        .h_full()
        .flex_none()
        .items_center()
        .gap_2()
        .pl((::theme::sizes::ACTIVITY_BAR_WIDTH - px(16.)) / 2.)
        .child(mark)
        .child(div().text_size(crate::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(cx.theme().foreground).child("Mirai"))
}

/// Ghost label button, as the project name and the File / Edit / View menu titles.
pub fn title_text_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).ghost().small().label(label)
}

/// The project folder path, muted and cut short.
pub fn folder_path_text(path: impl Into<SharedString>, cx: &App) -> Div {
    div().max_w(px(260.)).truncate().text_color(cx.theme().muted_foreground).child(path.into())
}

/// The git branch button.
pub fn branch_button(branch: impl Into<SharedString>, cx: &App) -> Button {
    let muted = cx.theme().muted_foreground;
    Button::new("title-branch").ghost().small().text_color(muted).icon(crate::mirai_icon("branch").text_color(muted)).label(branch).tooltip("Git changes")
}

/// The right dock toggle: `open` brightens the icon, `on_left` flips it.
pub fn dock_toggle_button(open: bool, on_left: bool, cx: &App) -> Button {
    let color = if open { tokens::foreground(cx) } else { cx.theme().muted_foreground };
    Button::new("dock-toggle")
        .ghost()
        .w(px(40.))
        .h(TITLE_BAR_HEIGHT)
        .rounded(tokens::button_radius())
        .icon(crate::mirai_icon(if on_left { "panel-left" } else { "panel-right" }).text_color(color))
        .tooltip("Toggle the right dock")
}

/// Which panel a layout toggle shows or hides.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LayoutPanel {
    Left,
    Bottom,
    Right,
}

/// One of the three layout toggles at the right of the bar: side bar, bottom panel, chat panel.
/// The panel's part of the icon is filled while `open`.
pub fn layout_toggle_button(panel: LayoutPanel, open: bool, cx: &App) -> Button {
    let (id, icon, tooltip) = match (panel, open) {
        (LayoutPanel::Left, true) => ("layout-toggle-left", "layout-left-on", "Hide the side bar"),
        (LayoutPanel::Left, false) => ("layout-toggle-left", "layout-left", "Show the side bar"),
        (LayoutPanel::Bottom, true) => ("layout-toggle-bottom", "layout-bottom-on", "Hide the bottom panel"),
        (LayoutPanel::Bottom, false) => ("layout-toggle-bottom", "layout-bottom", "Show the bottom panel"),
        (LayoutPanel::Right, true) => ("layout-toggle-right", "layout-right-on", "Hide the chat panel"),
        (LayoutPanel::Right, false) => ("layout-toggle-right", "layout-right", "Show the chat panel"),
    };
    let color = if open { tokens::foreground(cx) } else { cx.theme().muted_foreground };
    Button::new(id).ghost().w(px(28.)).h(px(28.)).rounded(tokens::button_radius()).icon(crate::mirai_icon(icon).text_color(color)).tooltip(tooltip)
}

/// Work in progress at the right, like Zed's update and indexing status.
pub fn running_status(running: usize, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex().gap_1().px_2().items_center().text_color(theme.muted_foreground).child(crate::spinner(theme.primary)).child(format!("{running} running"))
}

/// A red "REC 00:12" while the window is being recorded.
pub fn recording_badge(seconds: u64, cx: &App) -> Div {
    h_flex().px_2().items_center().text_color(cx.theme().danger).font_weight(FontWeight::SEMIBOLD).child(format!("● REC {:02}:{:02}", seconds / 60, seconds % 60))
}
