//! What the Tools menu lists, in three groups a web developer reaches for:
//! Inspect (look at the page), Test this page (change how it runs), Helpers (fill fields, convert text).
//! Options that used to open a dialog (user agent, JavaScript / CSS, sample text size) are now checks and submenus.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use super::dev::script_switches::css_is_off;
use super::dev::user_agent::user_agent_labels;
use super::everyday::lorem::LOREM_CHOICES;
use super::menu_rows::{recent_colours_row, run_tool, switch_row, tool_row};
use super::recent_colours::load_recent_colours;
use crate::MiraiWindow;

const DEVTOOLS_SHORTCUT: &str = "F12";
const SUBMENU_WIDTH: Pixels = px(200.);

fn open_devtools(this: &mut MiraiWindow, id: u32, window: &mut Window, cx: &mut Context<MiraiWindow>) {
    this.on_browser_shortcut(id, "f12", window, cx);
}

fn add_inspect(menu: PopupMenu, view: &Entity<MiraiWindow>, id: u32) -> PopupMenu {
    let mut menu = menu
        .separator()
        .label("Inspect")
        .item(tool_row("Pick a colour", "tool-colour-picker", Some("click copies".into()), run_tool(view, id, MiraiWindow::browser_tool_colour_picker)));
    let recent = load_recent_colours();
    if !recent.is_empty() {
        menu = menu.item(recent_colours_row(recent, view.clone()));
    }
    menu.item(tool_row("Identify fonts", "tool-font-finder", None, run_tool(view, id, MiraiWindow::browser_tool_font_finder)))
        .item(tool_row("Measure spacing", "tool-ruler", Some("Alt: gaps".into()), run_tool(view, id, MiraiWindow::browser_tool_ruler)))
        .item(tool_row("View as JSON", "tool-json", None, run_tool(view, id, MiraiWindow::browser_tool_json_viewer)))
}

fn user_agent_submenu(menu: PopupMenu, view: &Entity<MiraiWindow>, id: u32, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let selected = view.read(cx).browser_user_agent_index(id);
    let labels = user_agent_labels();
    let title = if selected == 0 { "User agent".to_string() } else { format!("User agent: {}", labels[selected]) };
    let view = view.clone();
    menu.submenu_with_icon(Some(ui::mirai_icon("tool-user-agent")), title, window, cx, move |submenu, _, _| {
        let mut submenu = submenu.min_w(SUBMENU_WIDTH);
        for (index, label) in labels.iter().enumerate() {
            let view = view.clone();
            submenu = submenu.item(PopupMenuItem::new(*label).checked(index == selected).on_click(move |_, _, cx| view.update(cx, |this, cx| this.browser_tool_set_user_agent(id, index, cx))));
        }
        submenu
    })
}

fn add_test_this_page(menu: PopupMenu, view: &Entity<MiraiWindow>, id: u32, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let javascript_off = view.read(cx).browser_javascript_off(id);
    let menu = menu
        .separator()
        .label("Test this page")
        .item(tool_row("Cookies and storage", "tool-cookies", None, run_tool(view, id, MiraiWindow::browser_tool_cookies)))
        .item(switch_row("Turn off JavaScript", "tool-disable-scripts", javascript_off, run_tool(view, id, MiraiWindow::browser_tool_toggle_javascript)))
        .item(switch_row("Turn off CSS", "tool-css", css_is_off(id), run_tool(view, id, MiraiWindow::browser_tool_toggle_css)));
    user_agent_submenu(menu, view, id, window, cx)
        .item(tool_row("Open on your phone", "tool-phone", Some("QR code".into()), run_tool(view, id, MiraiWindow::browser_tool_qr_code)))
        .item(tool_row("Full-page screenshot", "tool-screenshot", None, run_tool(view, id, MiraiWindow::browser_tool_screenshot)))
}

fn sample_text_submenu(menu: PopupMenu, view: &Entity<MiraiWindow>, id: u32, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let view = view.clone();
    menu.submenu_with_icon(Some(ui::mirai_icon("tool-lorem")), "Fill with sample text", window, cx, move |submenu, _, _| {
        let mut submenu = submenu.min_w(SUBMENU_WIDTH);
        for (label, size) in LOREM_CHOICES {
            let view = view.clone();
            submenu = submenu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| this.browser_tool_fill_lorem(id, size, window, cx))));
        }
        submenu
    })
}

fn add_helpers(menu: PopupMenu, view: &Entity<MiraiWindow>, id: u32, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let menu = menu.separator().label("Helpers");
    sample_text_submenu(menu, view, id, window, cx)
        .item(tool_row("Fill with a password", "tool-password", None, run_tool(view, id, MiraiWindow::browser_tool_password)))
        .item(tool_row("Encode, decode, timestamps", "tool-encode", None, run_tool(view, id, MiraiWindow::browser_tool_encode)))
        .item(tool_row("Video downloader", "tool-video-download", None, run_tool(view, id, MiraiWindow::browser_tool_video_downloader)))
}

/// The whole Tools menu for browser tab `id`.
pub(super) fn build_tools_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, id: u32, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let menu = menu.item(tool_row("Developer tools", "tool-devtools", Some(DEVTOOLS_SHORTCUT.into()), run_tool(view, id, open_devtools)));
    let menu = add_inspect(menu, view, id);
    let menu = add_test_this_page(menu, view, id, window, cx);
    add_helpers(menu, view, id, window, cx)
}
