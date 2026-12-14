//! Sidebar pieces from `ui::kit::shell`: header, switchers, section titles, project headings and thread rows.

use crate::catalog::{Piece, Shared};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use ui::kit::shell::sidebar_chrome::*;
use ui::kit::shell::thread_rows::{DetailLines, ThreadMeta, ThreadRowLook, compact_thread_row, detailed_thread_row, thread_meta};

const GROUP: &str = "Sidebar";
const THREAD_INDENT: Pixels = px(38.);

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Sidebar header", GROUP, "sidebar_header: workspace switcher, new thread, search, hide.", header).wide().search_words("workspace switcher plus search collapse"),
        Piece::new("Project switcher", GROUP, "project_switcher_button: focus-mode project with running badge.", project_switcher).wide().search_words("focus mode project dropdown"),
        Piece::new("Section and toolbar", GROUP, "section_title, list_toolbar with sort button.", section_and_toolbar).search_words("pinned threads projects sort"),
        Piece::new("Project headings", GROUP, "project_heading: working, other, folded. Hover shows + and menu.", project_headings).wide().search_words("folder chevron group"),
        Piece::new("Thread rows", GROUP, "compact_thread_row: idle, selected, running, needs you, select mode.", thread_rows).wide().search_words("thread list compact select"),
        Piece::new("Detailed thread rows", GROUP, "detailed_thread_row: agent and last reply lines.", detailed_rows).wide().search_words("thread list detailed reply"),
        Piece::new("Show more and empty", GROUP, "show_more_row and no_threads_row.", show_more).search_words("expand less no threads"),
    ]
}

fn panel() -> Div {
    v_flex().w_full().max_w(px(300.)).gap(ui::synara::SIDEBAR_ROW_GAP).px_1p5().py_1p5()
}

fn header(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let buttons = vec![
        sidebar_header_button("gallery-sb-new", "plus", "New thread  Ctrl N", &theme).into_any_element(),
        sidebar_header_button("gallery-sb-search", "search", "Search threads", &theme).into_any_element(),
        sidebar_header_button("gallery-sb-hide", "panel-left", "Hide the sidebar", &theme).into_any_element(),
    ];
    div().w(px(300.)).bg(theme.background).child(sidebar_header(workspace_switcher_button("All workspaces".to_string()), buttons)).into_any_element()
}

fn project_switcher(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let spinner = ui::kit::shell::thread_rows::running_spinner("gallery-switcher", theme.primary, cx);
    let badge = project_running_badge(2, spinner, &theme, cx);
    let content = project_switcher_content("mirai".to_string(), "14 threads".to_string(), Some(badge), &theme, cx);
    div().w(px(300.)).bg(theme.background).child(project_switcher_button(content, |menu, _, _| ui::picker_menu(menu))).into_any_element()
}

fn section_and_toolbar(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    panel().child(section_title("Pinned", &theme, cx)).child(list_toolbar("Threads", sort_button(cx), cx)).into_any_element()
}

fn heading(folder: &str, title: &'static str, folded: bool, working: bool, count: usize, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let actions = project_heading_actions(project_new_thread_button(folder, &theme), project_menu_button(folder, &theme), &theme);
    let look = ProjectHeadingLook { folder: folder.to_string(), title: title.into(), folded, is_working_folder: working, thread_count: count };
    project_heading(look, actions, window, cx).into_any_element()
}

fn project_headings(_: &Shared, window: &mut Window, cx: &mut App) -> AnyElement {
    panel()
        .child(heading("mirai", "mirai", false, true, 5, window, cx))
        .child(heading("vcard", "vcard", false, false, 2, window, cx))
        .child(heading("acme-crm", "acme-crm", true, false, 9, window, cx))
        .into_any_element()
}

fn thread_look(id: &str, title: &'static str, selected: bool, meta: ThreadMeta, with_checkbox: Option<bool>, window_theme: &gpui_kit::component::theme::Theme, cx: &mut App) -> ThreadRowLook {
    let checkbox = with_checkbox.map(|checked| checkbox(checked, window_theme));
    ThreadRowLook {
        id: id.to_string(),
        selected,
        indent: THREAD_INDENT,
        icon: ui::brand_icon("codex", px(12.), window_theme),
        title: title.into(),
        meta: thread_meta(meta, id, false, window_theme, cx),
        checkbox,
    }
}

fn checkbox(checked: bool, theme: &gpui_kit::component::theme::Theme) -> AnyElement {
    let box_div = div().flex_none().size(px(14.)).rounded(px(3.)).flex().items_center().justify_center();
    if checked {
        box_div.bg(theme.foreground).child(ui::mirai_icon("check").size(px(10.)).text_color(theme.background)).into_any_element()
    } else {
        box_div.border_1().border_color(theme.muted_foreground).into_any_element()
    }
}

fn thread_rows(_: &Shared, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let rows = [
        thread_look("g-idle", "Compare paid flags", false, ThreadMeta::Idle("3m".into()), None, &theme, cx),
        thread_look("g-selected", "Fix sidebar gap", true, ThreadMeta::Idle("now".into()), None, &theme, cx),
        thread_look("g-running", "Pull the orders table", false, ThreadMeta::Running, None, &theme, cx),
        thread_look("g-needs", "Approve the deploy", false, ThreadMeta::NeedsYou, None, &theme, cx),
        thread_look("g-pick", "Picked in select mode", true, ThreadMeta::Idle("2h".into()), Some(true), &theme, cx),
        thread_look("g-unpick", "Not picked", false, ThreadMeta::Idle("5d".into()), Some(false), &theme, cx),
    ];
    let elements: Vec<AnyElement> = rows.into_iter().map(|look| compact_thread_row(look, window, cx).into_any_element()).collect();
    panel().children(elements).into_any_element()
}

fn detailed_rows(_: &Shared, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let first = thread_look("d-one", "Compare paid flags", false, ThreadMeta::Running, None, &theme, cx);
    let second = thread_look("d-two", "Fix sidebar gap", true, ThreadMeta::Idle("12m".into()), None, &theme, cx);
    let first_lines = DetailLines { unread: true, agent_line: "Codex 01 · gpt-5.5-codex".into(), last_reply: "Three rows are paid without a gateway id.".into() };
    let second_lines = DetailLines { unread: false, agent_line: "Claude 02 · sonnet".into(), last_reply: "".into() };
    panel().child(detailed_thread_row(first, first_lines, window, cx)).child(detailed_thread_row(second, second_lines, window, cx)).into_any_element()
}

fn show_more(_: &Shared, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    panel().child(show_more_row("gallery", "Show 4 more".to_string(), THREAD_INDENT, window, cx)).child(no_threads_row(THREAD_INDENT, &theme, cx)).into_any_element()
}
