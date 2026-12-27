//! Top bar pieces of the v2 design (`.top` in the frames): mark, workspace and project pills, the search pill, icon
//! buttons and panel toggles. 36 px tall, in the panels' gray.

use super::icon_button::{hover_icon, icon_button};
use crate::kit::tokens;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, TitleBar, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub const TITLE_BAR_HEIGHT: Pixels = theme::sizes::TITLE_BAR_HEIGHT;
const PILL_HEIGHT: Pixels = px(26.);
const PILL_LABEL_MAX_WIDTH: Pixels = px(200.);
const SEARCH_WIDTH: Pixels = px(240.);
const SEARCH_HEIGHT: Pixels = px(24.);

/// The bar itself; put one `title_bar_row` inside.
pub fn title_bar_frame(row: impl IntoElement, cx: &App) -> TitleBar {
    TitleBar::new().pl(px(0.)).h(TITLE_BAR_HEIGHT).border_b_1().border_color(theme::palette(cx).line).bg(crate::synara::shell_bg(cx)).text_size(crate::synara::ui_size(cx)).child(row)
}

/// The row inside the bar.
pub fn title_bar_row() -> Div {
    h_flex().relative().size_full().min_w_0().items_center().gap(px(8.)).pl(px(6.)).pr(px(4.))
}

/// The 28 × 26 px place of the mark, 4 px from the first pill.
pub fn brand_slot(mark: impl IntoElement) -> Div {
    div().flex().flex_none().w(px(28.)).h(PILL_HEIGHT).items_center().justify_center().mr(px(-4.)).child(mark)
}

/// Which pill it is: the project's name is the one you read, the others are quieter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Strong,
    Quiet,
}

/// A text pill (`.pill`): workspace, project or branch. Chain `.dropdown_menu(..)` or `.on_click(..)`.
pub fn title_pill(id: impl Into<ElementId>, icon: Option<&'static str>, label: impl Into<SharedString>, caret: bool, tone: PillTone, cx: &App) -> Button {
    let palette = theme::palette(cx);
    let id = id.into();
    let group = SharedString::from(format!("title-pill-{id}"));
    let color = if tone == PillTone::Strong { palette.text } else { palette.text_soft };
    let weight = if tone == PillTone::Strong { FontWeight::MEDIUM } else { FontWeight::NORMAL };
    let label = div()
        .min_w_0()
        .max_w(PILL_LABEL_MAX_WIDTH)
        .truncate()
        .text_color(color)
        .font_weight(weight)
        .group_hover(group.clone(), move |label| label.text_color(palette.text))
        .child(label.into());
    Button::new(id)
        .ghost()
        .h(PILL_HEIGHT)
        .px(px(10.))
        .rounded(tokens::radius_lg())
        .group(group.clone())
        .child(
            h_flex()
                .gap(px(6.))
                .items_center()
                .children(icon.map(|name| hover_icon(name, palette.text_muted, palette.text_muted, group.clone())))
                .child(label)
                .when(caret, |row| row.child(hover_icon("chevron-down", palette.text_muted, palette.text_muted, group))),
        )
}

/// The "/" between the workspace and the project.
pub fn pill_slash(cx: &App) -> Div {
    div().flex_none().mx(px(-4.)).text_size(px(16.)).text_color(theme::palette(cx).line_strong).child("/")
}

/// The search pill in the bar's middle; `shortcut` is plain mono ("Ctrl K").
pub fn search_pill(id: &'static str, shortcut: SharedString, cx: &App) -> Stateful<Div> {
    let palette = theme::palette(cx);
    h_flex()
        .id(id)
        .group(id)
        .flex_none()
        .w(SEARCH_WIDTH)
        .h(SEARCH_HEIGHT)
        .px(px(8.))
        .gap(px(6.))
        .items_center()
        .rounded(tokens::radius_md())
        .bg(palette.hover)
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(palette.text_muted)
        .hover(move |pill| pill.bg(palette.active))
        .child(crate::mirai_icon("search").text_color(palette.text_muted))
        .child(div().flex_1().min_w_0().truncate().child("Search"))
        .child(div().flex_none().font_family(cx.theme().mono_font_family.clone()).font_weight(FontWeight::MEDIUM).child(shortcut))
}

/// Which panel a layout toggle shows or hides.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LayoutPanel {
    Left,
    Bottom,
    Right,
}

/// One of the three panel toggles at the right of the bar: brighter while its panel is open.
pub fn layout_toggle_button(panel: LayoutPanel, open: bool, cx: &App) -> Button {
    let (id, icon, tooltip) = match (panel, open) {
        (LayoutPanel::Left, true) => ("layout-toggle-left", "panel-left", "Hide side bar"),
        (LayoutPanel::Left, false) => ("layout-toggle-left", "panel-left", "Show side bar"),
        (LayoutPanel::Bottom, true) => ("layout-toggle-bottom", "panel-bottom", "Hide bottom panel"),
        (LayoutPanel::Bottom, false) => ("layout-toggle-bottom", "panel-bottom", "Show bottom panel"),
        (LayoutPanel::Right, true) => ("layout-toggle-right", "panel-right", "Hide agent panel"),
        (LayoutPanel::Right, false) => ("layout-toggle-right", "panel-right", "Show agent panel"),
    };
    icon_button(id, icon, open, cx).tooltip(tooltip)
}

/// "REC 00:12" in red while the window is being recorded.
pub fn recording_badge(seconds: u64, cx: &App) -> Div {
    let time = format!("REC {:02}:{:02}", seconds / 60, seconds % 60);
    h_flex().flex_none().items_center().text_size(px(12.)).text_color(cx.theme().danger).font_weight(FontWeight::SEMIBOLD).child(time)
}
