//! Window frame pieces from `ui::kit::shell`: activity bar, title bar, file tabs and thread tabs.

use super::row;
use crate::catalog::{Piece, Shared};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use ui::kit::shell::activity_bar::{activity_bar_frame, strip_button, strip_group};
use ui::kit::shell::tabs::{self, tab_bar, tab_label, tab_shell, tab_strip_row};
use ui::kit::shell::title_bar::{branch_button, brand_block, dock_toggle_button, folder_path_text, menu_toggle_button, recording_badge, running_status, title_bar_row, title_text_button};

const GROUP: &str = "Window frame";

pub fn pieces() -> Vec<Piece> {
    let mut pieces = vec![
        Piece::new("Activity bar", GROUP, "strip_button in the left strip: off, on, bell, settings.", activity_bar).search_words("rail icons left strip toggle"),
        Piece::new("Title bar", GROUP, "Brand, menu button, project items, running status, dock toggle. Window buttons not drawn.", title_bar).wide().search_words("top header brand menu branch project dock"),
        Piece::new("Title bar menu row", GROUP, "title_text_button for File / Edit / View.", title_menu_row).search_words("menu file edit view"),
        Piece::new("Title bar badges", GROUP, "running_status and recording_badge.", title_badges).search_words("rec running"),
        Piece::new("File tabs", GROUP, "tab_bar with saved, active, unsaved, pinned and preview tabs.", file_tabs).wide().search_words("editor tab dirty pinned preview close"),
        Piece::new("Thread tabs", GROUP, "tab_shell with spinner, terminal glyph and close slot.", thread_tabs).wide().search_words("chat tab running terminal"),
    ];
    pieces.extend(super::shell_sidebar::pieces());
    pieces
}

fn activity_bar(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let top = strip_group()
        .child(strip_button("gallery-new-thread", ui::mirai_icon("new-thread"), false, cx))
        .child(strip_button("gallery-threads", ui::mirai_icon("threads"), true, cx))
        .child(strip_button("gallery-explorer", ui::mirai_icon("explorer"), false, cx))
        .child(strip_button("gallery-terminal", ui::mirai_icon("terminal"), false, cx))
        .child(strip_button("gallery-usage", ui::mirai_icon("usage"), false, cx));
    let bottom = strip_group().child(strip_button("gallery-bell", ui::mirai_icon("bell"), false, cx)).child(strip_button("gallery-theme", ui::mirai_icon("moon"), false, cx)).child(strip_button("gallery-settings", ui::mirai_icon("settings"), false, cx));
    div().h(px(360.)).child(activity_bar_frame(theme::sizes::ACTIVITY_BAR_WIDTH, top, bottom, cx)).into_any_element()
}

fn title_bar(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let ink = if cx.theme().mode.is_dark() { 0xf5f5f5 } else { 0x1c2933 };
    let mark = svg().path("logo/mirai-mark.svg").text_color(rgb(ink)).size(px(16.)).flex_none();
    let row = title_bar_row()
        .child(brand_block(px(240.), mark, cx))
        .child(menu_toggle_button(cx))
        .child(title_text_button("gallery-title-project", "mirai"))
        .child(folder_path_text("F:/code/mirai", cx))
        .child(branch_button("main", cx))
        .child(div().flex_1())
        .child(running_status(2, cx))
        .child(dock_toggle_button(true, false, cx));
    div().w_full().h(px(38.)).bg(ui::synara::shell_bg(cx)).text_size(ui::synara::ui_size(cx)).child(row).into_any_element()
}

fn title_menu_row(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    let titles = ["Mirai", "File", "Edit", "View", "Go", "Run", "Window", "Help"];
    h_flex().items_center().children(titles.map(|title| title_text_button(SharedString::from(format!("gallery-menu-{title}")), title))).into_any_element()
}

fn title_badges(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    row().child(running_status(3, cx)).child(recording_badge(72, cx)).into_any_element()
}

fn file_tab(index: usize, name: &'static str, active: bool, dirty: bool, pinned: bool, preview: bool, theme: &gpui_kit::component::theme::Theme) -> AnyElement {
    let group = SharedString::from(format!("gallery-file-tab-{index}"));
    let close = tabs::file_tab_close_slot(index, dirty, pinned, active, group.clone(), theme, Box::new(|_, _| {}));
    tab_shell(group.clone(), active, theme).group(group).child(tab_label(name, preview)).child(close).into_any_element()
}

fn file_tabs(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let strip = tab_strip_row("gallery-file-tabs")
        .child(file_tab(0, "ui.rs", true, false, false, false, &theme))
        .child(file_tab(1, "composer.rs", false, true, false, false, &theme))
        .child(file_tab(2, "Cargo.toml", false, false, true, false, &theme))
        .child(file_tab(3, "preview.md", false, false, false, true, &theme));
    let menu = ui::mirai_icon("more").into_any_element();
    tab_bar(strip, Some(menu), cx).into_any_element()
}

fn thread_tab(index: usize, title: &'static str, active: bool, running: bool, terminal: bool, theme: &gpui_kit::component::theme::Theme) -> AnyElement {
    let group = SharedString::from(format!("gallery-thread-tab-{index}"));
    let close = tabs::thread_tab_close_slot(index, active, group.clone(), theme, Box::new(|_, _| {}));
    tab_shell(group.clone(), active, theme)
        .group(group)
        .children(running.then(tabs::thread_tab_spinner))
        .children(terminal.then(|| tabs::terminal_tab_icon(theme)))
        .child(tab_label(title, false))
        .child(close)
        .into_any_element()
}

fn thread_tabs(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let strip = tab_strip_row("gallery-thread-tabs")
        .child(thread_tab(0, "Compare paid flags", true, true, false, &theme))
        .child(thread_tab(1, "Fix sidebar gap", false, false, false, &theme))
        .child(thread_tab(2, "New terminal", false, false, true, &theme));
    div().w_full().h(px(32.)).bg(theme.tab_bar).child(strip).into_any_element()
}
