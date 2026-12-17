//! Tabs, like Zed's: a thin divider after every tab; the active tab takes the editor colour and covers the
//! strip's bottom line, so it reads as part of the editor below. Used by file tabs and thread tabs.

use crate::kit::tokens;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const CLOSE_BUTTON: Pixels = px(24.);
const TAB_LABEL_MAX_WIDTH: Pixels = px(180.);
pub const TAB_BAR_HEIGHT: Pixels = px(32.);
const THREAD_TAB_ACCENT: u32 = 0xf26f3d;

/// Called when a tab's close button is clicked.
pub type CloseTab = Box<dyn Fn(&mut Window, &mut App) + 'static>;

pub fn tab_shell(id: SharedString, active: bool, theme: &Theme) -> Stateful<Div> {
    h_flex()
        .id(id)
        .relative()
        .h_full()
        .flex_none()
        .px_3()
        .gap_2()
        .items_center()
        .cursor_pointer()
        .text_size(theme.font_size)
        .border_color(theme.border)
        .border_r_1()
        .when(active, |tab| tab.bg(theme.background).text_color(theme.foreground).mb(px(-1.)).pb(px(1.)))
        .when(!active, |tab| {
            let hover_fill = theme.list_hover;
            tab.text_color(theme.muted_foreground).hover(move |style| style.bg(hover_fill))
        })
}

/// The scrolling row that holds the tabs.
pub fn tab_strip_row(id: &'static str) -> Stateful<Div> {
    h_flex().id(id).flex_1().min_w_0().h_full().overflow_x_scroll()
}

/// The whole bar: tabs on the left, `trailing` (the ⋯ menu) at the right.
pub fn tab_bar(tabs: impl IntoElement, trailing: Option<AnyElement>, cx: &App) -> Div {
    h_flex()
        .h(TAB_BAR_HEIGHT)
        .w_full()
        .flex_none()
        .bg(cx.theme().tab_bar)
        .border_b_1()
        .border_color(crate::synara::inset_border(cx))
        .child(tabs)
        .children(trailing.map(|menu| div().px_1().flex_none().child(menu)))
}

/// A tab's title.
pub fn tab_label(title: impl Into<SharedString>, italic: bool) -> Div {
    div().min_w_0().max_w(TAB_LABEL_MAX_WIDTH).truncate().when(italic, |label| label.italic()).child(title.into())
}

/// The right end of a file tab: a pin when pinned, else a dot while unsaved, an x on hover and on the active tab.
pub fn file_tab_close_slot(index: usize, dirty: bool, pinned: bool, active: bool, group: SharedString, theme: &Theme, on_close: CloseTab) -> AnyElement {
    if pinned {
        return div().size(CLOSE_BUTTON).mr(px(-6.)).flex_none().flex().items_center().justify_center().child(crate::mirai_icon("pin").size(px(14.)).text_color(theme.muted_foreground)).into_any_element();
    }
    let close_hidden = dirty || !active;
    let dot = div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .group_hover(group.clone(), |style| style.invisible())
        .child(div().size_2().rounded_full().bg(theme.warning));
    let close = div().absolute().inset_0().when(close_hidden, |slot| slot.invisible()).group_hover(group, |style| style.visible()).child(
        Button::new(("close-file", index))
            .ghost()
            .with_size(CLOSE_BUTTON)
            .rounded(tokens::button_radius())
            .icon(crate::mirai_icon("close").text_color(theme.muted_foreground))
            .tooltip("Close")
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                on_close(window, cx);
            }),
    );
    div().relative().size(CLOSE_BUTTON).mr(px(-6.)).flex_none().when(dirty, |slot| slot.child(dot)).child(close).into_any_element()
}

/// The right end of a thread tab: an x on hover and on the active tab.
pub fn thread_tab_close_slot(index: usize, active: bool, group: SharedString, theme: &Theme, on_close: CloseTab) -> Div {
    div().size(CLOSE_BUTTON).mr(px(-6.)).flex_none().when(!active, |slot| slot.invisible()).group_hover(group, |style| style.visible()).child(
        Button::new(("close-thread-tab", index))
            .ghost()
            .with_size(CLOSE_BUTTON)
            .rounded(tokens::button_radius())
            .icon(crate::mirai_icon("close").text_color(theme.muted_foreground))
            .tooltip("Close tab")
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                on_close(window, cx);
            }),
    )
}

/// The spinner a thread tab shows while its thread runs.
pub fn thread_tab_spinner() -> impl IntoElement {
    crate::spinner(rgb(THREAD_TAB_ACCENT).into())
}

/// The terminal glyph of a "new terminal" tab.
pub fn terminal_tab_icon(theme: &Theme) -> gpui_kit::component::Icon {
    crate::mirai_icon("terminal").size(px(14.)).text_color(theme.muted_foreground)
}
