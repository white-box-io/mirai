//! Upload from the thread panel: which of the open thread's files are not on the server yet, per-file upload
//! progress, and the row menu (diff, upload, force upload, keep local). Upload itself always asks first.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use project_panel::UploadProgress;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::MiraiWindow;

const REFRESH_EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(crate) struct ThreadUploads {
    thread_id: String,
    loaded_at: Option<Instant>,
    loading: bool,
    /// The thread's folder is linked to a server.
    pub linked: bool,
    /// Changed files whose current bytes were never uploaded through Mirai.
    pub pending: HashSet<PathBuf>,
    pub progress: HashMap<PathBuf, UploadProgress>,
}

impl ThreadUploads {
    pub(crate) fn pending_sorted(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = self.pending.iter().cloned().collect();
        files.sort();
        files
    }

    /// The next refresh re-reads the files (after an upload, say).
    pub(crate) fn mark_stale(&mut self) {
        self.loaded_at = None;
    }
}

impl MiraiWindow {
    /// Re-reads the open thread's pending uploads off the UI thread, at most every few seconds.
    pub(crate) fn refresh_thread_uploads(&mut self, cx: &mut Context<Self>) {
        if !self.show_thread_info || self.thread_uploads.loading {
            return;
        }
        let Some(thread_id) = self.selected_thread.clone() else { return };
        let fresh = self.thread_uploads.thread_id == thread_id && self.thread_uploads.loaded_at.is_some_and(|loaded| loaded.elapsed() < REFRESH_EVERY);
        if fresh {
            return;
        }
        let Some((cwd, touched)) = self.hub.read().thread(&thread_id).map(|thread| (thread.cwd.clone(), thread.files_touched.iter().cloned().collect::<Vec<String>>())) else { return };
        if self.thread_uploads.thread_id != thread_id {
            self.thread_uploads = ThreadUploads { thread_id: thread_id.clone(), ..Default::default() };
        }
        self.thread_uploads.loading = true;
        let work = cx.background_executor().spawn(async move {
            let connection = office::connection_for(&cwd)?;
            let groups = hub::upload_groups(&[(String::new(), touched)], &connection.local_root);
            let pending: HashSet<PathBuf> = groups.into_iter().filter(|(title, _)| title.is_empty()).flat_map(|(_, files)| files).collect();
            Some(pending)
        });
        cx.spawn(async move |this, cx| {
            let pending = work.await;
            this.update(cx, |this, cx| {
                if this.thread_uploads.thread_id != thread_id {
                    return;
                }
                this.thread_uploads.loading = false;
                this.thread_uploads.loaded_at = Some(Instant::now());
                this.thread_uploads.linked = pending.is_some();
                this.thread_uploads.pending = pending.unwrap_or_default();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The mark at the end of a file row: upload progress, else "not on the server yet".
    pub(crate) fn upload_mark(&self, index: usize, path: &Path, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme();
        let (element, tooltip): (AnyElement, String) = match self.thread_uploads.progress.get(path) {
            Some(UploadProgress::Waiting) => (Spinner::new().xsmall().color(theme.primary).into_any_element(), "Uploading...".into()),
            Some(UploadProgress::Done) => (ui::mirai_icon("check").xsmall().text_color(theme.success).into_any_element(), "Uploaded and verified".into()),
            Some(UploadProgress::Failed(note)) => (ui::mirai_icon("x-circle").xsmall().text_color(theme.danger).into_any_element(), note.clone()),
            None if self.thread_uploads.pending.contains(path) => {
                (ui::mirai_icon("upload").xsmall().text_color(theme.muted_foreground).into_any_element(), "Not uploaded yet (right-click for server actions)".into())
            }
            None => return None,
        };
        Some(div().id(("thread-upload-mark", index)).flex_none().child(element).tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)).into_any_element())
    }
}

/// Right-click menu of a file row: server actions when the thread's folder is linked to a server.
pub(crate) fn file_row_menu(menu: PopupMenu, mirai: &WeakEntity<MiraiWindow>, path: &Path, linked: bool) -> PopupMenu {
    if !linked {
        return menu.label("This folder is not linked to a server");
    }
    let item = |menu: PopupMenu, label: &'static str, action: fn(&mut MiraiWindow, PathBuf, &mut Window, &mut Context<MiraiWindow>)| {
        let mirai = mirai.clone();
        let path = path.to_path_buf();
        menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
            mirai.update(cx, |this, cx| action(this, path.clone(), window, cx)).ok();
        }))
    };
    let menu = item(menu.min_w(px(200.)), "Diff with Server", MiraiWindow::diff_with_server);
    let menu = item(menu, "Upload to Server", MiraiWindow::confirm_upload_file);
    let menu = item(menu, "Force Upload to Server", MiraiWindow::confirm_force_upload).separator();
    item(menu, "Keep this file local", MiraiWindow::keep_local)
}
