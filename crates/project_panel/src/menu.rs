//! The right-click menu, in Zed's order. Office items show only for linked projects and never touch the server themselves.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::{ProjectPanel, ProjectPanelEvent};

const MENU_MIN_WIDTH: Pixels = px(230.);

#[derive(Clone)]
pub(crate) struct MenuTarget {
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_root: bool,
}

type PanelAction = fn(&mut ProjectPanel, &Path, &mut Window, &mut Context<ProjectPanel>);

fn add_item(menu: PopupMenu, label: &'static str, enabled: bool, panel: &Entity<ProjectPanel>, target: &MenuTarget, action: PanelAction) -> PopupMenu {
    let panel = panel.clone();
    let path = target.path.clone();
    menu.item(PopupMenuItem::new(label).disabled(!enabled).on_click(move |_, window, cx| {
        panel.update(cx, |panel, cx| action(panel, &path, window, cx));
    }))
}

pub(crate) fn build(menu: PopupMenu, panel: &Entity<ProjectPanel>, target: &MenuTarget, cx: &App) -> PopupMenu {
    let can_paste = panel.read(cx).has_clipboard();
    let linked = panel.read(cx).is_office_linked(&target.path);
    let item = |menu: PopupMenu, label: &'static str, enabled: bool, action: PanelAction| add_item(menu, label, enabled, panel, target, action);
    let not_root = !target.is_root;
    let office_file = !target.is_dir;

    let menu = menu.min_w(MENU_MIN_WIDTH);
    let menu = item(menu, "New File", true, |panel, path, window, cx| panel.start_new(false, path, window, cx));
    let menu = item(menu, "New Folder", true, |panel, path, window, cx| panel.start_new(true, path, window, cx)).separator();
    let menu = item(menu, "Reveal in File Explorer", true, |panel, path, _, cx| panel.reveal_in_explorer(path, cx));
    let menu = item(menu, "Open in Terminal", true, |panel, path, _, cx| panel.open_terminal_at(path, cx)).separator();
    let can_compare = panel.read(cx).compare_source().is_some_and(|source| source != target.path);
    let menu = item(menu, "Select for Compare", office_file, |panel, path, _, cx| panel.select_for_compare(path, cx));
    let menu = item(menu, "Compare with Selected", office_file && can_compare, |panel, path, _, cx| panel.compare_with_selected(path, cx));
    let menu = item(menu, "File History", office_file, |_, path, _, cx| cx.emit(ProjectPanelEvent::FileHistory(path.to_path_buf()))).separator();
    let menu = item(menu, "Cut", not_root, |panel, path, _, cx| panel.remember_for_paste(path.to_path_buf(), true, cx));
    let menu = item(menu, "Copy", not_root, |panel, path, _, cx| panel.remember_for_paste(path.to_path_buf(), false, cx));
    let menu = item(menu, "Duplicate", not_root, |panel, path, _, cx| panel.duplicate(path, cx));
    let menu = item(menu, "Paste", can_paste, |panel, path, _, cx| panel.paste_into(path, cx)).separator();
    let menu = item(menu, "Copy Path", true, |panel, path, _, cx| panel.copy_path_text(path, false, cx));
    let menu = item(menu, "Copy Relative Path", true, |panel, path, _, cx| panel.copy_path_text(path, true, cx));
    let menu = item(menu, "Copy File Name", true, |panel, path, _, cx| panel.copy_file_name(path, true, cx));
    let menu = item(menu, "Copy File Name without Extension", true, |panel, path, _, cx| panel.copy_file_name(path, false, cx)).separator();
    let menu = item(menu, "Rename", not_root, |panel, path, window, cx| panel.start_rename(path.to_path_buf(), window, cx));
    let menu = item(menu, "Delete", not_root, |panel, path, window, cx| panel.confirm_delete(path.to_path_buf(), window, cx));
    if !linked {
        return menu;
    }
    let menu = menu.separator();
    let menu = item(menu, "Fast Backup", true, |_, path, _, cx| cx.emit(ProjectPanelEvent::FastBackup(path.to_path_buf())));
    let menu = item(menu, "Download from Server", true, |_, path, _, cx| cx.emit(ProjectPanelEvent::DownloadFromServer(path.to_path_buf())));
    let menu = item(menu, "Upload to Server", true, |_, path, _, cx| cx.emit(ProjectPanelEvent::UploadToServer(path.to_path_buf())));
    let menu = item(menu, "Force Upload to Server", true, |_, path, _, cx| cx.emit(ProjectPanelEvent::ForceUpload(path.to_path_buf())));
    item(menu, "Diff with Server", office_file, |_, path, _, cx| cx.emit(ProjectPanelEvent::DiffWithServer(path.to_path_buf())))
}
