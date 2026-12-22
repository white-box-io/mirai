//! Top bar, like Zed's: thread search over the sidebar, a menu button, then project and workspace.
//! The menu button swaps the project items for the File / Edit / View menu row. Window buttons sit at the right.

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::title_bar::{
    LayoutPanel, brand_block, folder_path_text, layout_toggle_button, menu_toggle_button, menu_toggle_slot, recording_badge, running_status, title_bar_frame, title_bar_row,
    title_text_button,
};

use crate::keymap::*;
use crate::{MiraiWindow, SettingsTab, short_folder_name};

type MenuAction = fn(&mut MiraiWindow, &mut Window, &mut Context<MiraiWindow>);

enum MenuEntry {
    Item(&'static str, MenuAction),
    Separator,
}

use MenuEntry::{Item, Separator};

fn application_menus() -> Vec<(&'static str, Vec<MenuEntry>)> {
    vec![
        (
            "Mirai",
            vec![
                Item("Settings", |this, _, cx| this.open_settings(SettingsTab::Look, cx)),
                Item("Accounts", |this, _, cx| this.open_accounts(cx)),
                Separator,
                Item("Quit", |this, window, cx| this.request_quit(window, cx)),
            ],
        ),
        (
            "File",
            vec![
                Item("New thread", |this, _, cx| this.new_thread(None, cx)),
                Item("Open folder…", |this, _, cx| this.pick_project_folder(cx)),
                Item("Open WSL folder…", |this, window, cx| this.pick_wsl_project_folder(window, cx)),
                Item("Open recent project", |this, window, cx| this.on_open_recent_projects(&OpenRecentProjects, window, cx)),
                Separator,
                Item("Save file", |this, window, cx| this.on_save_file(&SaveFile, window, cx)),
                Item("Close file tab", |this, window, cx| this.on_close_file(&CloseFile, window, cx)),
            ],
        ),
        (
            "Edit",
            vec![
                Item("Format document", |this, window, cx| this.on_format_document(&FormatDocument, window, cx)),
                Item("Command palette", |this, window, cx| this.on_open_command_palette(&OpenCommandPalette, window, cx)),
            ],
        ),
        (
            "View",
            vec![
                Item("Side bar", |this, _, cx| this.toggle_sidebar(cx)),
                Item("Chat panel", |this, _, cx| this.toggle_chat(cx)),
                Item("Explorer", |this, window, cx| this.on_toggle_project_panel(&ToggleProjectPanel, window, cx)),
                Item("Terminal", |this, _, cx| this.toggle_bottom_terminal(cx)),
                Item("Problems", |this, window, cx| this.on_toggle_problems(&ToggleProblems, window, cx)),
                Separator,
                Item("Light or dark", |this, window, cx| this.on_toggle_theme(&ToggleTheme, window, cx)),
            ],
        ),
        (
            "Go",
            vec![
                Item("Go to file", |this, window, cx| this.on_open_file_finder(&OpenFileFinder, window, cx)),
                Item("Go to line", |this, window, cx| this.on_go_to_line(&GoToLine, window, cx)),
                Item("Search in project", |this, window, cx| this.on_focus_project_search(&FocusProjectSearch, window, cx)),
                Item("Show the open thread", |this, window, cx| this.on_show_thread(&ShowThread, window, cx)),
            ],
        ),
        (
            "Run",
            vec![Item("Accounts, quotas and limits", |this, _, cx| this.open_accounts(cx)), Item("Usage: tokens and cost", |this, _, cx| this.open_usage(cx))],
        ),
        (
            "Window",
            vec![
                Item("Accounts", |this, _, cx| this.open_accounts(cx)),
                Item("Usage", |this, _, cx| this.open_usage(cx)),
                Item("Database", |this, _, cx| this.open_database(cx)),
                Separator,
                Item("Minimize", |_, window, _| window.minimize_window()),
            ],
        ),
        (
            "Help",
            vec![
                Item("Mirai docs", |_, _, cx| crate::docs_window::open_docs_window(cx)),
                Item("Replay the intro", |this, window, cx| this.open_onboarding(window, cx)),
            ],
        ),
    ]
}

/// A red "REC 00:12" while the window is being recorded.
fn render_recording_badge(cx: &App) -> Option<impl IntoElement + use<>> {
    let seconds = crate::browser::studio::window_recorder::elapsed_seconds()?;
    Some(recording_badge(seconds, cx))
}

impl MiraiWindow {
    /// `left_segment_width` is the activity strip plus the sidebar, or None while the sidebar is hidden.
    pub(crate) fn render_title_bar(&mut self, left_segment_width: Option<Pixels>, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hamburger = menu_toggle_button(cx).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(|this, _, _, cx| {
            this.show_app_menu = !this.show_app_menu;
            cx.notify();
        }));
        let middle = if self.show_app_menu { self.render_menu_row(cx).into_any_element() } else { self.render_project_items(cx).into_any_element() };

        let row = title_bar_row()
            .children(left_segment_width.map(|width| self.render_brand(width, cx)))
            .map(|row| match left_segment_width {
                Some(_) => row.child(hamburger),
                None => row.child(menu_toggle_slot(hamburger, ::theme::sizes::ACTIVITY_BAR_WIDTH)),
            })
            .child(middle)
            .child(div().flex_1())
            .children(render_recording_badge(cx))
            .children(self.render_running_status(cx))
            .child(self.render_mmwm_button(cx))
            .child(self.render_layout_toggles(cx));
        title_bar_frame(row, cx)
    }

    /// Opens multi work mode, the window for agents on many projects at once (Ctrl+Alt+M).
    fn render_mmwm_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::component::ActiveTheme as _;
        use gpui_kit::component::button::{Button, ButtonVariants as _};
        Button::new("open-mmwm")
            .ghost()
            .w(px(28.))
            .h(px(28.))
            .rounded(ui::kit::tokens::button_radius())
            .icon(ui::mirai_icon("workers").text_color(cx.theme().muted_foreground))
            .tooltip("Multi work mode (Ctrl+Alt+M)")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.open_multi_work_mode(cx)))
    }

    /// Side bar, bottom panel and chat panel toggles, each filled while its panel is open.
    fn render_layout_toggles(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .items_center()
            .gap_0p5()
            .pr_1()
            .child(
                layout_toggle_button(LayoutPanel::Left, self.show_sidebar, cx)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .child(
                layout_toggle_button(LayoutPanel::Bottom, self.bottom_open, cx)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_bottom_panel(cx))),
            )
            .child(
                layout_toggle_button(LayoutPanel::Right, self.chat_open, cx)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dock(cx))),
            )
    }

    fn render_brand(&self, width: Pixels, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        brand_block(width, crate::mirai_mark::mirai_mark(px(16.), cx), cx)
    }

    fn render_menu_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        h_flex().items_center().children(application_menus().into_iter().map(|(title, _)| {
            let view = view.clone();
            let menu_title = title;
            title_text_button(SharedString::from(format!("menu-{title}")), title)
                .when(title == "Mirai", |button| button.font_weight(FontWeight::SEMIBOLD))
                .dropdown_menu(move |menu, _, _| {
                    let entries = application_menus().into_iter().find(|(title, _)| *title == menu_title).map(|(_, entries)| entries).unwrap_or_default();
                    let mut menu = menu;
                    for entry in entries {
                        menu = match entry {
                            Item(label, action) => {
                                let view = view.clone();
                                menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                                    view.update(cx, |this, cx| action(this, window, cx));
                                }))
                            }
                            Separator => menu.separator(),
                        };
                    }
                    ui::picker_menu(menu)
                })
        }))
    }

    fn render_project_items(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let working_folder = self.project_root.clone();
        let project_name = self.hub.read().project_for_folder(&working_folder).map(|(_, name)| name).unwrap_or_else(|| short_folder_name(&working_folder));
        // The git branch shows only in the chat composer.
        h_flex()
            .items_center()
            .gap_1()
            .child(self.render_title_project_switcher(project_name, cx))
            .child(folder_path_text(working_folder.clone(), cx))
    }

    /// Work in progress, shown at the right like Zed's update and indexing status.
    fn render_running_status(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let running = self.hub.read().running_thread_count();
        (running > 0).then(|| running_status(running, cx))
    }
}
