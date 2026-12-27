//! The sidebar around the thread rows: header, workspace and project switchers, section titles,
//! list toolbar, project headings and "Show more".

use crate::kit::tokens;
use crate::synara;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const ROW_HEIGHT: Pixels = px(30.);
const HEADER_HEIGHT: Pixels = px(32.);
const HEADER_BUTTON: Pixels = px(26.);

/// What a project heading shows.
pub struct ProjectHeadingLook {
    pub folder: String,
    pub title: SharedString,
    pub folded: bool,
    pub is_working_folder: bool,
    pub thread_count: usize,
}

pub fn section_title(label: &'static str, theme: &Theme, cx: &App) -> Div {
    h_flex().h(ROW_HEIGHT).flex_none().pl_2().items_center().text_size(synara::ui_xs_size(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(label)
}

/// The top row: workspace switcher, then icon buttons at the right.
pub fn sidebar_header(workspace_switcher: impl IntoElement, buttons: Vec<AnyElement>) -> Div {
    h_flex()
        .h(HEADER_HEIGHT)
        .flex_none()
        .pl(px(14.))
        .pr(px(6.))
        .gap(px(2.))
        .items_center()
        .child(workspace_switcher)
        .child(div().flex_1())
        .children(buttons)
}

pub fn sidebar_header_button(id: &'static str, icon_name: &'static str, tooltip: &'static str, theme: &Theme) -> Button {
    Button::new(id).ghost().with_size(HEADER_BUTTON).rounded(tokens::radius_md()).icon(crate::mirai_icon(icon_name).text_color(theme.muted_foreground)).tooltip(tooltip)
}

/// The workspace name with a caret; add `.dropdown_menu(..)`.
pub fn workspace_switcher_button(label: String) -> Button {
    Button::new("workspace-switcher").ghost().small().rounded(tokens::button_radius()).label(label).font_weight(FontWeight::SEMIBOLD).dropdown_caret(true)
}

/// What the project switcher button holds: project name, thread count, an optional "N running" badge.
pub fn project_switcher_content(title: String, thread_count_label: String, running_badge: Option<AnyElement>, theme: &Theme, cx: &App) -> Div {
    let small_text = synara::ui_xs_size(cx);
    h_flex()
        .w_full()
        .gap_2()
        .items_center()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .items_start()
                .child(div().w_full().truncate().text_size(synara::ui_lg_size(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(title))
                .child(div().text_size(small_text).text_color(theme.muted_foreground).child(thread_count_label)),
        )
        .children(running_badge)
        .child(crate::mirai_icon("chevrons-up-down").size(px(14.)).text_color(theme.muted_foreground))
}

/// "N running" with a spinner, for projects other than the open one.
pub fn project_running_badge(count: usize, spinner: AnyElement, theme: &Theme, cx: &App) -> AnyElement {
    h_flex()
        .flex_none()
        .gap_1()
        .items_center()
        .child(spinner)
        .child(div().text_size(synara::ui_xs_size(cx)).text_color(theme.primary).child(format!("{count} running")))
        .into_any_element()
}

/// The wide project switcher button; `build_menu` fills the menu it opens.
pub fn project_switcher_button(content: Div, build_menu: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static) -> Div {
    let button = Button::new("project-switcher").ghost().w_full().h(px(44.)).px_2().rounded(tokens::button_radius()).child(content);
    div().w_full().px_1p5().pb_1().child(button.dropdown_menu(build_menu))
}

/// "Threads" or "Projects" with the sort button at the right.
pub fn list_toolbar(label: &'static str, sort_button: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .h(ROW_HEIGHT)
        .flex_none()
        .mt(synara::SIDEBAR_ROW_GAP)
        .pl_2()
        .items_center()
        .child(div().flex_1().min_w_0().truncate().text_size(synara::ui_xs_size(cx)).font_weight(FontWeight::MEDIUM).text_color(cx.theme().muted_foreground).child(label))
        .child(sort_button)
}

/// The sort and view button; it sits in the sidebar header next to +, sized like the header's other buttons.
pub fn sort_button(cx: &App) -> Button {
    Button::new("sort-projects").ghost().with_size(HEADER_BUTTON).rounded(tokens::radius_md()).icon(crate::mirai_icon("list-filter").text_color(cx.theme().muted_foreground)).tooltip("Sort and view")
}

pub fn show_more_row(folder: &str, label: String, indent: Pixels, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    synara::sidebar_row(format!("show-more-{folder}"), false, window, cx)
        .h(ROW_HEIGHT)
        .pl(indent)
        .text_size(synara::ui_xs_size(cx))
        .text_color(cx.theme().muted_foreground)
        .child(div().flex_1().min_w_0().truncate().child(label))
}

/// Grey "No threads" line under a project.
pub fn no_threads_row(indent: Pixels, theme: &Theme, cx: &App) -> Div {
    h_flex().h(ROW_HEIGHT).pl(indent).items_center().text_size(synara::ui_size(cx)).text_color(theme.muted_foreground).child("No threads")
}

/// A project heading: chevron, folder, name, count when folded, hover actions. Chain `.on_click` on the result.
pub fn project_heading(look: ProjectHeadingLook, actions: Div, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let row = synara::sidebar_row(format!("project-{}", look.folder), false, window, cx);
    let theme = cx.theme().clone();
    let (name_color, name_weight) = if look.is_working_folder { (theme.foreground, FontWeight::MEDIUM) } else { (theme.muted_foreground, FontWeight::NORMAL) };
    let chevron = if look.folded { "chevron-right" } else { "chevron-down" };
    row.group("project-heading")
        .h(ROW_HEIGHT)
        .mt(synara::SIDEBAR_ROW_GAP)
        .child(crate::mirai_icon(chevron).text_color(theme.muted_foreground))
        .child(crate::mirai_icon("folder").text_color(theme.muted_foreground))
        .child(div().flex_1().min_w_0().truncate().font_weight(name_weight).text_color(name_color).child(look.title))
        .when(look.folded, |row| {
            row.child(div().flex_none().text_size(synara::ui_xs_size(cx)).text_color(theme.muted_foreground).group_hover("project-heading", |style| style.invisible()).child(look.thread_count.to_string()))
        })
        .child(actions)
}

/// The "+" and "⋯" buttons that show while the heading is hovered.
pub fn project_heading_actions(new_thread_button: impl IntoElement, menu_button: impl IntoElement, theme: &Theme) -> Div {
    h_flex()
        .flex_none()
        .absolute()
        .right_1()
        .invisible()
        .group_hover("project-heading", |style| style.visible())
        .bg(theme.sidebar)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(new_thread_button)
        .child(menu_button)
}

pub fn project_new_thread_button(folder: &str, theme: &Theme) -> Button {
    Button::new(SharedString::from(format!("new-in-{folder}"))).ghost().with_size(HEADER_BUTTON).rounded(tokens::radius_md()).icon(crate::mirai_icon("plus").text_color(theme.muted_foreground)).tooltip("New thread here")
}

pub fn project_menu_button(folder: &str, theme: &Theme) -> Button {
    Button::new(SharedString::from(format!("menu-{folder}"))).ghost().with_size(HEADER_BUTTON).rounded(tokens::radius_md()).icon(crate::mirai_icon("more").text_color(theme.muted_foreground)).tooltip("Project actions")
}
