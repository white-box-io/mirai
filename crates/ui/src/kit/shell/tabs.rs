//! Tabs of the v2 design (`.tabs` and `.tab`): 28 px pills in a 38 px row with a hairline under it. The open tab is
//! raised with a 1 px edge. Used by file, browser, thread and terminal tabs.

use crate::kit::tokens;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub const TAB_BAR_HEIGHT: Pixels = theme::sizes::TAB_BAR_HEIGHT;
pub const TAB_HEIGHT: Pixels = px(28.);
const TAB_LABEL_MAX_WIDTH: Pixels = px(240.);
const CLOSE_ICON: Pixels = px(16.);
/// The close button reaches 2 px past its icon on every side.
const CLOSE_BUTTON: Pixels = px(20.);
const UNSAVED_DOT: Pixels = px(6.);

/// Called when a tab's close button is clicked.
pub type CloseTab = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// The 38 px row that holds tabs and, at its right end, icon buttons.
pub fn tab_row(cx: &App) -> Div {
    let palette = theme::palette(cx);
    h_flex().h(TAB_BAR_HEIGHT).w_full().flex_none().px(px(6.)).gap(px(2.)).items_center().bg(palette.panel).border_b_1().border_color(palette.line)
}

/// The open tab's look: raised, with a 1 px edge.
pub fn raised_tab_fill<E: Styled>(tab: E, cx: &App) -> E {
    let palette = theme::palette(cx);
    tab.bg(palette.raised).border_1().border_color(palette.line_strong)
}

/// One tab. Give it a `.group(..)` for the close button, then add an icon, `tab_label` and a close slot.
pub fn tab_shell(id: impl Into<SharedString>, active: bool, theme: &Theme) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .relative()
        .h(TAB_HEIGHT)
        .flex_none()
        .px(px(9.))
        .gap(px(8.))
        .items_center()
        .rounded(tokens::radius_lg())
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .text_size(theme.font_size)
        .when(active, |tab| tab.bg(theme.secondary).border_color(theme.input).text_color(theme.foreground))
        .when(!active, |tab| {
            let (hover_fill, hover_text) = (theme.list_hover, theme.popover_foreground);
            tab.text_color(theme.muted_foreground).hover(move |tab| tab.bg(hover_fill).text_color(hover_text))
        })
}

/// The scrolling row that holds the tabs.
pub fn tab_strip_row(id: &'static str) -> Stateful<Div> {
    h_flex().id(id).flex_1().min_w_0().h_full().gap(px(2.)).items_center().overflow_x_scroll()
}

/// The whole bar: tabs on the left, `trailing` buttons at the right.
pub fn tab_bar(tabs: impl IntoElement, trailing: Option<AnyElement>, cx: &App) -> Div {
    tab_row(cx).child(tabs).children(trailing.map(|buttons| div().flex_none().child(buttons)))
}

/// A tab's title.
pub fn tab_label(title: impl Into<SharedString>, italic: bool) -> Div {
    div().min_w_0().max_w(TAB_LABEL_MAX_WIDTH).truncate().when(italic, |label| label.italic()).child(title.into())
}

/// The right end of a file tab: a pin when pinned, a dot while unsaved, an x on hover and on the open tab.
pub fn file_tab_close_slot(index: usize, dirty: bool, pinned: bool, active: bool, group: SharedString, theme: &Theme, on_close: CloseTab) -> AnyElement {
    if pinned {
        return crate::mirai_icon("pin").text_color(theme.muted_foreground).into_any_element();
    }
    let button = close_button(("close-file", index), "Close", theme, on_close);
    if dirty { unsaved_slot(button, group, theme).into_any_element() } else { close_slot(button, active, group, theme).into_any_element() }
}

/// The right end of a thread tab: an x on hover and on the open tab.
pub fn thread_tab_close_slot(index: usize, active: bool, group: SharedString, theme: &Theme, on_close: CloseTab) -> Div {
    close_slot(close_button(("close-thread-tab", index), "Close tab", theme, on_close), active, group, theme)
}

/// The x of any tab, for a tab kind with its own id.
pub fn close_button(id: impl Into<ElementId>, tooltip: &'static str, theme: &Theme, on_close: CloseTab) -> Button {
    Button::new(id)
        .ghost()
        .with_size(CLOSE_BUTTON)
        .rounded(tokens::radius_sm())
        .icon(crate::mirai_icon("close").size(CLOSE_ICON).text_color(theme.muted_foreground))
        .tooltip(tooltip)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_close(window, cx);
        })
}

/// The open tab keeps room for its x. On other tabs the x takes no room and lies over the end of the title on hover.
pub fn close_slot(button: Button, active: bool, group: SharedString, theme: &Theme) -> Div {
    if active {
        return div().relative().flex_none().size(CLOSE_ICON).child(centered(button, CLOSE_ICON));
    }
    div().absolute().top(px(3.)).right(px(4.)).size(CLOSE_BUTTON).rounded(tokens::radius_sm()).bg(theme.list_hover).invisible().group_hover(group, |slot| slot.visible()).child(button)
}

/// A dot while unsaved; the x takes its place on hover.
fn unsaved_slot(button: Button, group: SharedString, theme: &Theme) -> Div {
    let dot = div().size(UNSAVED_DOT).rounded_full().bg(theme.popover_foreground).group_hover(group.clone(), |dot| dot.invisible());
    let close = centered(button, UNSAVED_DOT).invisible().group_hover(group, |slot| slot.visible());
    div().relative().flex_none().size(UNSAVED_DOT).child(dot).child(close)
}

/// The button centred over a box of `size`, reaching past it.
fn centered(button: Button, size: Pixels) -> Div {
    let reach = (size - CLOSE_BUTTON) / 2.;
    div().absolute().top(reach).left(reach).size(CLOSE_BUTTON).child(button)
}

/// The spinner a thread tab shows while its thread runs.
pub fn thread_tab_spinner(cx: &App) -> impl IntoElement + use<> {
    crate::spinner(theme::palette(cx).text_soft)
}

/// The terminal glyph of a "new terminal" tab.
pub fn terminal_tab_icon(theme: &Theme) -> gpui_kit::component::Icon {
    crate::mirai_icon("terminal").text_color(theme.muted_foreground)
}

/// The tab at the pointer's height in a narrower row (terminal tabs, `.ttab`): 26 px tall, 12.5 px text.
pub fn small_tab_shell(id: impl Into<SharedString>, active: bool, cx: &App) -> Stateful<Div> {
    tab_shell(id, active, cx.theme()).h(px(26.)).gap(px(6.)).text_size(px(12.5))
}
