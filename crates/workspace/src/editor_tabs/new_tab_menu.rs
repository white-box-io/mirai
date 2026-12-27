//! The + button of the tab row: a new file, a new browser tab, or a file to open.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::Path;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::dock_tabs::DockPane;
use crate::keymap::OpenFileFinder;
use crate::{MiraiWindow, NoticeExt as _};

impl MiraiWindow {
    pub(super) fn render_new_tab_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        Button::new("editor-new-tab")
            .ghost()
            .w(px(28.))
            .h(px(26.))
            .rounded(ui::kit::tokens::radius_md())
            .icon(ui::mirai_icon("plus").size(px(14.)).text_color(cx.theme().muted_foreground))
            .tooltip("New tab")
            .dropdown_menu(move |menu, _, _| {
                let (file_view, browser_view, open_view) = (view.clone(), view.clone(), view.clone());
                let menu = menu
                    .item(PopupMenuItem::new("New file").on_click(move |_, window, cx| file_view.update(cx, |this, cx| this.create_file_from_picker(window, cx))))
                    .item(PopupMenuItem::new("New browser tab").on_click(move |_, _, cx| browser_view.update(cx, |this, cx| this.add_dock_pane(DockPane::Browser, cx))))
                    .item(PopupMenuItem::new("Open file\u{2026}").on_click(move |_, window, cx| open_view.update(cx, |this, cx| this.on_open_file_finder(&OpenFileFinder, window, cx))));
                ui::picker_menu(menu)
            })
    }

    /// Asks where the file goes, creates it empty (an existing file is only opened) and opens it.
    fn create_file_from_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_new_path(Path::new(&self.project_root), Some("untitled.txt"));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else { return };
            let created = OpenOptions::new().write(true).create_new(true).open(&path).map(drop);
            let _ = this.update_in(cx, |this, window, cx| match created {
                Err(error) if error.kind() != ErrorKind::AlreadyExists => this.hub.read_notice(format!("Could not create the file: {error}")),
                _ => this.open_file(path, window, cx),
            });
        })
        .detach();
    }
}
