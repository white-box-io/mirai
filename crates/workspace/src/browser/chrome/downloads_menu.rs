//! One download's rows in the toolbar Downloads menu: its status line, then the buttons that fit its state.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser_pane::{Download, DownloadStatus, download_status, download_status_label};

/// "report.pdf" from a full download path.
fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn action_item(label: &str, view: &Entity<MiraiWindow>, work: impl Fn(&mut MiraiWindow, &mut Context<MiraiWindow>) + 'static) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(format!("      {label}")).on_click(move |_, _, cx| view.update(cx, |this, cx| work(this, cx)))
}

pub(super) fn add_download_items(menu: PopupMenu, download: &Download, view: &Entity<MiraiWindow>) -> PopupMenu {
    let name = if download.path.is_empty() { file_name(&download.url) } else { file_name(&download.path) };
    let (key, path) = (download.key, download.path.clone());
    let status = download_status(download);
    let open_when_done = status == DownloadStatus::Done;
    let mut menu = menu.item(PopupMenuItem::new(download_status_label(&name, download)).on_click(move |_, _, cx| {
        if open_when_done {
            cx.open_with_system(std::path::Path::new(&path));
        }
    }));
    let cancel = action_item("Cancel", view, move |this, cx| this.browser_cancel_download(key, cx));
    match status {
        DownloadStatus::Running => {
            menu = menu.item(action_item("Pause", view, move |this, cx| this.browser_pause_download(key, cx))).item(cancel);
        }
        DownloadStatus::Paused => {
            menu = menu.item(action_item("Resume", view, move |this, cx| this.browser_resume_download(key, cx))).item(cancel);
        }
        DownloadStatus::Interrupted => {
            menu = menu.item(action_item("Retry", view, move |this, cx| this.browser_resume_download(key, cx))).item(cancel);
        }
        DownloadStatus::Done => {
            menu = menu.item(action_item("Show in folder", view, move |this, cx| this.browser_show_download_in_folder(key, cx)));
        }
        DownloadStatus::Failed => {}
    }
    menu
}
