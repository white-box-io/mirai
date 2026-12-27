//! Window frame pieces from `ui::kit::shell`: sidebar tabs, title bar, file tabs and thread tabs.

use super::row;
use crate::catalog::{Piece, Shared};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::icon_button;
use ui::kit::shell::side_tabs::{TabMark, side_tab, side_tab_row};
use ui::kit::shell::tabs::{self, tab_bar, tab_label, tab_shell, tab_strip_row};
use ui::kit::shell::title_bar::{LayoutPanel, PillTone, TITLE_BAR_HEIGHT, brand_slot, layout_toggle_button, pill_slash, recording_badge, search_pill, title_bar_row, title_pill};

const GROUP: &str = "Window frame";

pub fn pieces() -> Vec<Piece> {
    let mut pieces = vec![
        Piece::new("Sidebar tabs", GROUP, "side_tab: open, resting, has something, needs you.", side_tabs).search_words("rail icons left strip views"),
        Piece::new("Title bar", GROUP, "Mark, workspace, project and branch pills, search, bell and panel toggles. Window buttons not drawn.", title_bar).wide().search_words("top header brand menu branch project dock"),
        Piece::new("Recording badge", GROUP, "recording_badge.", title_badges).search_words("rec"),
        Piece::new("File tabs", GROUP, "tab_bar with saved, active, unsaved, pinned and preview tabs.", file_tabs).wide().search_words("editor tab dirty pinned preview close"),
        Piece::new("Thread tabs", GROUP, "tab_shell with spinner, terminal glyph and close slot.", thread_tabs).wide().search_words("chat tab running terminal"),
    ];
    pieces.extend(super::shell_sidebar::pieces());
    pieces
}

fn side_tabs(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let tabs = side_tab_row(cx)
        .child(side_tab("gallery-side-threads", "threads", "Threads", true, TabMark::None, cx))
        .child(side_tab("gallery-side-explorer", "explorer", "Files", false, TabMark::None, cx))
        .child(side_tab("gallery-side-git", "branch", "Git", false, TabMark::Has, cx))
        .child(side_tab("gallery-side-bell", "bell", "Questions", false, TabMark::NeedsYou, cx));
    div().w(px(280.)).child(tabs).into_any_element()
}

fn title_bar(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let mark = svg().path("logo/mirai-mark.svg").text_color(theme::palette(cx).text).size(px(16.)).flex_none();
    let row = title_bar_row()
        .child(brand_slot(mark))
        .child(title_pill("gallery-title-workspace", None, "Personal", true, PillTone::Quiet, cx))
        .child(pill_slash(cx))
        .child(title_pill("gallery-title-project", None, "mirai", true, PillTone::Strong, cx))
        .child(title_pill("gallery-title-branch", Some("branch"), "main", true, PillTone::Quiet, cx))
        .child(div().flex_1())
        .child(search_pill("gallery-title-search", "Ctrl K".into(), cx))
        .child(div().flex_1())
        .child(icon_button("gallery-title-bell", "bell", false, cx))
        .child(layout_toggle_button(LayoutPanel::Left, true, cx))
        .child(layout_toggle_button(LayoutPanel::Bottom, false, cx))
        .child(layout_toggle_button(LayoutPanel::Right, true, cx));
    div().w_full().h(TITLE_BAR_HEIGHT).bg(ui::synara::shell_bg(cx)).text_size(ui::synara::ui_size(cx)).child(row).into_any_element()
}

fn title_badges(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    row().child(recording_badge(72, cx)).into_any_element()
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

fn thread_tab(index: usize, title: &'static str, active: bool, running: bool, terminal: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let group = SharedString::from(format!("gallery-thread-tab-{index}"));
    let close = tabs::thread_tab_close_slot(index, active, group.clone(), theme, Box::new(|_, _| {}));
    tab_shell(group.clone(), active, theme)
        .group(group)
        .children(running.then(|| tabs::thread_tab_spinner(cx)))
        .children(terminal.then(|| tabs::terminal_tab_icon(theme)))
        .child(tab_label(title, false))
        .child(close)
        .into_any_element()
}

fn thread_tabs(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let strip = tab_strip_row("gallery-thread-tabs")
        .child(thread_tab(0, "Compare paid flags", true, true, false, cx))
        .child(thread_tab(1, "Fix sidebar gap", false, false, false, cx))
        .child(thread_tab(2, "New terminal", false, false, true, cx));
    tabs::tab_row(cx).w_full().child(strip).into_any_element()
}
