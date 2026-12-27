//! The menu button: one dropdown with the Mirai / File / Edit / View / Go / Run / Window / Help submenus.

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::*;
use ui::kit::shell::icon_button::icon_button;

use crate::keymap::*;
use crate::{MiraiWindow, SettingsTab};

const MENU_WIDTH: Pixels = px(200.);

type MenuAction = fn(&mut MiraiWindow, &mut Window, &mut Context<MiraiWindow>);
/// The action whose shortcut the entry shows.
type Shortcut = Option<fn() -> Box<dyn Action>>;

enum MenuEntry {
    Item(&'static str, MenuAction, Shortcut),
    Separator,
}

use MenuEntry::{Item, Separator};

fn application_menus() -> Vec<(&'static str, Vec<MenuEntry>)> {
    vec![
        (
            "Mirai",
            vec![
                Item("Settings", |this, _, cx| this.open_settings(SettingsTab::Look, cx), Some(|| Box::new(OpenSettings))),
                Item("Accounts", |this, _, cx| this.open_accounts(cx), Some(|| Box::new(OpenAccounts))),
                Separator,
                Item("Quit", |this, window, cx| this.request_quit(window, cx), None),
            ],
        ),
        (
            "File",
            vec![
                Item("New thread", |this, _, cx| this.new_thread(None, cx), Some(|| Box::new(NewThread))),
                Item("Open folder…", |this, _, cx| this.pick_project_folder(cx), None),
                Item("Open WSL folder…", |this, window, cx| this.pick_wsl_project_folder(window, cx), None),
                Item("Open recent project", |this, window, cx| this.on_open_recent_projects(&OpenRecentProjects, window, cx), Some(|| Box::new(OpenRecentProjects))),
                Separator,
                Item("Save file", |this, window, cx| this.on_save_file(&SaveFile, window, cx), Some(|| Box::new(SaveFile))),
                Item("Close file tab", |this, window, cx| this.on_close_file(&CloseFile, window, cx), Some(|| Box::new(CloseFile))),
            ],
        ),
        (
            "Edit",
            vec![
                Item("Format document", |this, window, cx| this.on_format_document(&FormatDocument, window, cx), Some(|| Box::new(FormatDocument))),
                Item("Command palette", |this, window, cx| this.on_open_command_palette(&OpenCommandPalette, window, cx), Some(|| Box::new(OpenCommandPalette))),
            ],
        ),
        (
            "View",
            vec![
                Item("Side bar", |this, _, cx| this.toggle_sidebar(cx), Some(|| Box::new(ToggleSidebar))),
                Item("Chat panel", |this, _, cx| this.toggle_chat(cx), Some(|| Box::new(ToggleChatPanel))),
                Item("Explorer", |this, window, cx| this.on_toggle_project_panel(&ToggleProjectPanel, window, cx), Some(|| Box::new(ToggleProjectPanel))),
                Item("Terminal", |this, _, cx| this.toggle_bottom_terminal(cx), Some(|| Box::new(ToggleClaudePanel))),
                Item("Problems", |this, window, cx| this.on_toggle_problems(&ToggleProblems, window, cx), Some(|| Box::new(ToggleProblems))),
                Separator,
                Item("Light or dark", |this, window, cx| this.on_toggle_theme(&ToggleTheme, window, cx), Some(|| Box::new(ToggleTheme))),
            ],
        ),
        (
            "Go",
            vec![
                Item("Go to file", |this, window, cx| this.on_open_file_finder(&OpenFileFinder, window, cx), Some(|| Box::new(OpenFileFinder))),
                Item("Go to line", |this, window, cx| this.on_go_to_line(&GoToLine, window, cx), Some(|| Box::new(GoToLine))),
                Item("Search in project", |this, window, cx| this.on_focus_project_search(&FocusProjectSearch, window, cx), Some(|| Box::new(FocusProjectSearch))),
                Item("Show the open thread", |this, window, cx| this.on_show_thread(&ShowThread, window, cx), Some(|| Box::new(ShowThread))),
            ],
        ),
        (
            "Run",
            vec![
                Item("Accounts, quotas and limits", |this, _, cx| this.open_accounts(cx), Some(|| Box::new(OpenAccounts))),
                Item("Usage: tokens and cost", |this, _, cx| this.open_usage(cx), Some(|| Box::new(OpenUsage))),
            ],
        ),
        (
            "Window",
            vec![
                Item("Accounts", |this, _, cx| this.open_accounts(cx), Some(|| Box::new(OpenAccounts))),
                Item("Usage", |this, _, cx| this.open_usage(cx), Some(|| Box::new(OpenUsage))),
                Item("Database", |this, _, cx| this.open_database(cx), Some(|| Box::new(OpenDatabase))),
                Separator,
                Item("Minimize", |_, window, _| window.minimize_window(), None),
            ],
        ),
        (
            "Help",
            vec![
                Item("Mirai docs", |_, _, cx| crate::docs_window::open_docs_window(cx), None),
                Item("Replay the intro", |this, window, cx| this.open_onboarding(window, cx), None),
            ],
        ),
    ]
}

fn menu_item(label: &'static str, action: MenuAction, shortcut: Shortcut, view: &Entity<MiraiWindow>) -> PopupMenuItem {
    let view = view.clone();
    let item = PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| action(this, window, cx)));
    match shortcut {
        Some(shortcut_action) => item.action(shortcut_action()),
        None => item,
    }
}

fn fill_submenu(mut menu: PopupMenu, title: &str, view: &Entity<MiraiWindow>) -> PopupMenu {
    let entries = application_menus().into_iter().find(|(menu_title, _)| *menu_title == title).map(|(_, entries)| entries).unwrap_or_default();
    for entry in entries {
        menu = match entry {
            Item(label, action, shortcut) => menu.item(menu_item(label, action, shortcut, view)),
            Separator => menu.separator(),
        };
    }
    menu.min_w(MENU_WIDTH)
}

impl MiraiWindow {
    pub(super) fn render_app_menu_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        // No mouse-down handler here: the dropdown opens on it and already keeps the window from dragging.
        icon_button("title-menu", "menu", false, cx).tooltip("Menu").dropdown_menu(move |mut menu, window, cx| {
            for (title, _) in application_menus() {
                let view = view.clone();
                menu = menu.submenu(title, window, cx, move |submenu, _, _| fill_submenu(submenu, title, &view));
            }
            menu.min_w(MENU_WIDTH).max_w(MENU_WIDTH)
        })
    }
}
