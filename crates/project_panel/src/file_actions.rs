//! What the context menu and keys do to files: clipboard, copy paths, delete, open elsewhere.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::file_ops::{self, copy_recursive, move_path, move_to_recycle_bin, unique_path_in};
use crate::tree::name_of;
use crate::{ProjectPanel, ProjectPanelEvent};

#[derive(Clone)]
pub(crate) struct PanelClipboard {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

impl ProjectPanel {
    pub(crate) fn has_clipboard(&self) -> bool {
        self.clipboard.as_ref().is_some_and(|clipboard| clipboard.paths.iter().any(|path| path.exists()))
    }

    pub(crate) fn compare_source(&self) -> Option<&Path> {
        self.compare_source.as_deref().filter(|path| path.is_file())
    }

    pub(crate) fn select_for_compare(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.compare_source = Some(path.to_path_buf());
        self.notice(format!("Selected {} for compare", crate::tree::name_of(path)), cx);
    }

    pub(crate) fn compare_with_selected(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(left) = self.compare_source().map(Path::to_path_buf) else { return };
        cx.emit(ProjectPanelEvent::CompareFiles { left, right: path.to_path_buf() });
    }

    pub(crate) fn notice(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        cx.emit(ProjectPanelEvent::Notice(message.into()));
    }

    /// Runs `job` off the UI thread; `finish` runs on the UI thread when it worked, else the error becomes a notice.
    pub(crate) fn run_job<T: Send + 'static>(
        &mut self,
        job: impl FnOnce() -> Result<T, String> + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let work = cx.background_executor().spawn(async move { job() });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |panel, cx| match outcome {
                Ok(value) => finish(panel, value, cx),
                Err(message) => panel.notice(message, cx),
            });
        })
        .detach();
    }

    pub(crate) fn remember_for_paste(&mut self, path: PathBuf, cut: bool, cx: &mut Context<Self>) {
        self.remember_paths_for_paste(vec![path], cut, cx);
    }

    pub(crate) fn remember_paths_for_paste(&mut self, paths: Vec<PathBuf>, cut: bool, cx: &mut Context<Self>) {
        self.clipboard = Some(PanelClipboard { paths, cut });
        cx.notify();
    }

    pub(crate) fn paste_into(&mut self, target: &Path, cx: &mut Context<Self>) {
        let Some(clipboard) = self.clipboard.clone() else { return };
        let folder = if target.is_dir() { target.to_path_buf() } else { target.parent().map(Path::to_path_buf).unwrap_or_default() };
        let plan: Vec<(PathBuf, PathBuf)> = clipboard
            .paths
            .iter()
            .filter(|source| source.exists())
            .filter(|source| !(clipboard.cut && source.parent() == Some(folder.as_path())))
            .map(|source| (source.clone(), unique_path_in(&folder, &name_of(source), source.is_dir())))
            .collect();
        self.transfer(plan, clipboard.cut, Some(folder), cx);
    }

    pub(crate) fn duplicate(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(parent) = path.parent() else { return };
        let copy = unique_path_in(parent, &name_of(path), path.is_dir());
        self.transfer(vec![(path.to_path_buf(), copy)], false, None, cx);
    }

    pub(crate) fn transfer(&mut self, plan: Vec<(PathBuf, PathBuf)>, cut: bool, open_folder: Option<PathBuf>, cx: &mut Context<Self>) {
        if plan.is_empty() {
            return;
        }
        let work = plan.clone();
        let job = move || {
            for (from, to) in &work {
                if cut { move_path(from, to)? } else { copy_recursive(from, to)? }
            }
            Ok(())
        };
        self.run_job(
            job,
            move |panel, (), cx| {
                if cut {
                    panel.clipboard = None;
                }
                if let Some(folder) = open_folder.filter(|folder| Some(folder) != panel.root.as_ref()) {
                    panel.expanded.insert(folder);
                }
                panel.selected = plan.last().map(|(_, to)| to.clone());
                panel.reload(cx);
                panel.refresh_git_status(cx);
                if let Some(path) = panel.selected.clone() {
                    panel.scroll_to_path(&path);
                }
                if cut {
                    for (from, to) in plan {
                        cx.emit(ProjectPanelEvent::PathMoved { from, to });
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn copy_path_text(&mut self, path: &Path, relative: bool, cx: &mut Context<Self>) {
        let text = match (&self.root, relative) {
            (Some(root), true) => {
                let relative = file_ops::relative_path(root, path);
                if relative.is_empty() { ".".to_string() } else { relative }
            }
            _ => path.to_string_lossy().replace('/', "\\"),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    pub(crate) fn copy_file_name(&mut self, path: &Path, with_extension: bool, cx: &mut Context<Self>) {
        let name = if with_extension { path.file_name() } else { path.file_stem() };
        let text = name.map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    pub(crate) fn confirm_delete(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let mut targets = self.delete_targets(path);
        if targets.len() > 1 {
            self.confirm_delete_many(targets, window, cx);
            return;
        }
        let Some(path) = targets.pop() else { return };
        if self.root.as_deref() == Some(path.as_path()) {
            return;
        }
        let view = cx.entity();
        let name = name_of(&path);
        let detail = if path.is_dir() { "The folder and everything in it move to the Recycle Bin." } else { "The file moves to the Recycle Bin." };
        let verb = if path.is_dir() { "Delete folder" } else { "Delete file" };
        window.open_dialog(cx, move |dialog, _, cx| {
            let view = view.clone();
            let path = path.clone();
            dialog
                .title(format!("Delete {name}?"))
                .child(v_flex().gap_2().child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(::theme::palette(cx).text_soft).child(detail)))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("delete-cancel").label("Cancel").ghost().h(px(28.))))
                        .child(DialogAction::new().child(Button::new("delete-ok").label(verb).danger().h(px(28.)))),
                )
                .on_ok(move |_, _, cx| {
                    view.update(cx, |panel, cx| panel.delete(path.clone(), cx));
                    true
                })
        });
    }

    fn delete(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        cx.emit(ProjectPanelEvent::PathRemoved(path.clone()));
        let name = name_of(&path);
        let gone = path.clone();
        self.run_job(
            move || move_to_recycle_bin(&path),
            move |panel, (), cx| {
                panel.expanded.retain(|folder| !folder.starts_with(&gone));
                if panel.selected.as_ref().is_some_and(|selected| selected.starts_with(&gone)) {
                    panel.selected = None;
                }
                panel.reload(cx);
                panel.refresh_git_status(cx);
                panel.notice(format!("Moved {name} to the Recycle Bin"), cx);
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn reveal_in_explorer(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Err(message) = file_ops::reveal_in_explorer(path) {
            self.notice(message, cx);
        }
    }

    pub(crate) fn open_terminal_at(&mut self, path: &Path, cx: &mut Context<Self>) {
        let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
        if let Err(message) = file_ops::open_terminal(folder) {
            self.notice(message, cx);
        }
    }
}
