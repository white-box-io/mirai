//! The tree's upload mode: only files waiting to go to the server, grouped (one group per thread, or one
//! group for a full server compare). The window fills the groups; upload itself asks in the window.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::tree::name_of;
use crate::{INDENT, ProjectPanel, ProjectPanelEvent, ROW_PADDING, TREE_ROW_HEIGHT};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UploadMode {
    /// Files agents queued with office_upload_queue. No server call. (Thread changes upload from the thread panel.)
    Queued,
    /// Every project file compared with the server.
    ServerCompare,
}

#[derive(Clone, PartialEq, Debug)]
pub struct UploadGroup {
    pub title: String,
    pub files: Vec<PathBuf>,
}

/// Where one file is in a running upload; shown at the end of its row.
#[derive(Clone, PartialEq, Debug)]
pub enum UploadProgress {
    Waiting,
    Done,
    Failed(String),
}

#[derive(Clone, PartialEq)]
pub(crate) enum UploadView {
    Off,
    Loading(UploadMode),
    Ready(UploadMode, Vec<UploadGroup>),
}

pub(crate) enum UploadRow {
    Group(usize),
    File(PathBuf),
}

impl UploadView {
    pub(crate) fn mode(&self) -> Option<UploadMode> {
        match self {
            UploadView::Off => None,
            UploadView::Loading(mode) | UploadView::Ready(mode, _) => Some(*mode),
        }
    }

    pub(crate) fn groups(&self) -> &[UploadGroup] {
        match self {
            UploadView::Ready(_, groups) => groups,
            UploadView::Off | UploadView::Loading(_) => &[],
        }
    }

    pub(crate) fn all_files(&self) -> Vec<PathBuf> {
        self.groups().iter().flat_map(|group| group.files.iter().cloned()).collect()
    }

    pub(crate) fn rows(&self) -> Vec<UploadRow> {
        let mut rows = Vec::new();
        for (index, group) in self.groups().iter().enumerate() {
            rows.push(UploadRow::Group(index));
            rows.extend(group.files.iter().cloned().map(UploadRow::File));
        }
        rows
    }

    pub(crate) fn title(&self) -> String {
        match self {
            UploadView::Off => String::new(),
            UploadView::Loading(UploadMode::Queued) => "Reading the queue...".into(),
            UploadView::Loading(UploadMode::ServerCompare) => "Comparing with the server...".into(),
            UploadView::Ready(UploadMode::Queued, _) => format!("Queued by agents ({})", self.all_files().len()),
            UploadView::Ready(UploadMode::ServerCompare, _) => format!("Differs from server ({})", self.all_files().len()),
        }
    }

    pub(crate) fn empty_note(&self) -> Option<&'static str> {
        match self {
            UploadView::Loading(UploadMode::Queued) => Some("Reading the queue..."),
            UploadView::Loading(UploadMode::ServerCompare) => Some("Comparing every file with the server..."),
            UploadView::Ready(UploadMode::Queued, groups) if groups.is_empty() => Some("Nothing queued. Thread changes upload from the thread panel."),
            UploadView::Ready(UploadMode::ServerCompare, groups) if groups.is_empty() => Some("Nothing to upload: the server matches."),
            _ => None,
        }
    }
}

fn shown_path(path: &Path, root: Option<&Path>) -> String {
    root.and_then(|root| path.strip_prefix(root).ok()).map(|relative| relative.to_string_lossy().replace('\\', "/")).unwrap_or_else(|| name_of(path))
}

impl ProjectPanel {
    /// The window starts an upload: every file shows as waiting.
    pub fn start_upload_progress(&mut self, files: &[PathBuf], cx: &mut Context<Self>) {
        for file in files {
            self.upload_progress.insert(file.clone(), UploadProgress::Waiting);
        }
        cx.notify();
    }

    pub fn set_upload_progress(&mut self, file: PathBuf, progress: UploadProgress, cx: &mut Context<Self>) {
        self.upload_progress.insert(file, progress);
        cx.notify();
    }

    /// The first waiting file in list order is the one uploading now (uploads run one by one, in order).
    fn uploading_now(&self) -> Option<PathBuf> {
        self.upload_view.all_files().into_iter().find(|file| self.upload_progress.get(file) == Some(&UploadProgress::Waiting))
    }

    fn render_progress(&self, index: usize, path: &Path, uploading_now: bool, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme();
        let (icon, color, tooltip) = match self.upload_progress.get(path)? {
            UploadProgress::Waiting if uploading_now => (ui::mirai_icon("loader"), theme.primary, "Uploading...".to_string()),
            UploadProgress::Waiting => (ui::mirai_icon("clock"), theme.muted_foreground, "Waiting".to_string()),
            UploadProgress::Done => (ui::mirai_icon("check"), theme.success, "Uploaded and verified".to_string()),
            UploadProgress::Failed(note) => (ui::mirai_icon("x-circle"), theme.danger, note.clone()),
        };
        let icon = if uploading_now { Spinner::new().small().color(color).into_any_element() } else { Icon::new(icon).small().text_color(color).into_any_element() };
        Some(div().id(("upload-progress", index)).flex_none().child(icon).tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)).into_any_element())
    }

    pub(crate) fn render_upload_rows(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows = self.upload_view.rows();
        let uploading_now = self.uploading_now();
        range
            .filter_map(|index| match rows.get(index)? {
                UploadRow::Group(group_index) => Some(self.render_group_row(index, *group_index, cx).into_any_element()),
                UploadRow::File(path) => Some(self.render_upload_file_row(index, path.clone(), uploading_now.as_ref() == Some(path), cx).into_any_element()),
            })
            .collect()
    }

    fn render_group_row(&self, index: usize, group_index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let group = self.upload_view.groups()[group_index].clone();
        let theme = cx.theme();
        let count = group.files.len();
        let files = group.files.clone();
        h_flex()
            .id(("upload-group", index))
            .h(TREE_ROW_HEIGHT)
            .w_full()
            .pl(ROW_PADDING)
            .pr_2()
            .gap_1()
            .items_center()
            .text_size(ui::synara::ui_size(cx))
            .child(ui::mirai_icon("message").small().text_color(theme.muted_foreground))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(group.title))
            .child(div().text_xs().text_color(theme.muted_foreground).child(count.to_string()))
            .child(
                Button::new(("upload-group-button", index))
                    .ghost()
                    .with_size(ui::ICON_BUTTON)
                    .icon(ui::mirai_icon("upload"))
                    .tooltip("Upload this group (asks first)")
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(ProjectPanelEvent::UploadFiles(files.clone())))),
            )
    }

    fn render_upload_file_row(&self, index: usize, path: PathBuf, uploading_now: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let progress = self.render_progress(index, &path, uploading_now, cx);
        let theme = cx.theme();
        let palette = theme::palette(cx);
        let selected = self.selected.as_ref() == Some(&path);
        let label = shown_path(&path, self.root.as_deref());
        let target = path.clone();
        let root = self.root.clone();
        let view = cx.entity();
        let clicked = path.clone();
        h_flex()
            .id(("upload-file", index))
            .h(TREE_ROW_HEIGHT)
            .w_full()
            .pl(ROW_PADDING + INDENT)
            .pr_2()
            .gap(px(6.))
            .items_center()
            .rounded(ui::kit::tokens::radius_lg())
            .cursor_pointer()
            .text_size(ui::synara::ui_size(cx))
            .when(selected, |row| row.bg(palette.active).text_color(palette.text).font_weight(FontWeight::MEDIUM))
            .when(!selected, |row| row.hover(move |style| style.bg(palette.hover)))
            .child(ui::mirai_icon("file").small().text_color(theme.muted_foreground))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(progress)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(clicked.clone());
                cx.emit(ProjectPanelEvent::OpenFile(clicked.clone()));
                cx.notify();
            }))
            .context_menu(move |popup, _, _| upload_row_menu(popup, &view, &target, root.as_deref()))
    }
}

/// The file, then each folder above it up to the project root: `_Memory/work/a.md` → itself, `_Memory/work`, `_Memory`.
fn keep_local_choices(path: &Path, root: Option<&Path>) -> Vec<(String, PathBuf)> {
    let Some(root) = root else { return Vec::new() };
    let mut choices = vec![("Keep this file local".to_string(), path.to_path_buf())];
    for folder in path.ancestors().skip(1).take_while(|folder| *folder != root && folder.starts_with(root)) {
        choices.push((format!("Keep folder {} local", shown_path(folder, Some(root))), folder.to_path_buf()));
    }
    choices
}

fn upload_row_menu(menu: PopupMenu, panel: &Entity<ProjectPanel>, path: &Path, root: Option<&Path>) -> PopupMenu {
    let emit = |menu: PopupMenu, label: String, event: ProjectPanelEvent| {
        let panel = panel.clone();
        menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
            let event = event.clone();
            panel.update(cx, |_, cx| cx.emit(event));
        }))
    };
    let mut menu = menu.min_w(px(230.));
    menu = emit(menu, "Diff with Server".into(), ProjectPanelEvent::DiffWithServer(path.to_path_buf()));
    menu = emit(menu, "Upload to Server".into(), ProjectPanelEvent::UploadToServer(path.to_path_buf()));
    menu = emit(menu, "Force Upload to Server".into(), ProjectPanelEvent::ForceUpload(path.to_path_buf())).separator();
    for (label, kept) in keep_local_choices(path, root) {
        menu = emit(menu, label, ProjectPanelEvent::KeepLocal(kept));
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn keep_local_offers_file_then_parent_folders() {
        let root = Path::new("F:/site");
        let labels: Vec<String> = keep_local_choices(Path::new("F:/site/_Memory/work/a.md"), Some(root)).into_iter().map(|(label, _)| label).collect();
        assert_eq!(labels, ["Keep this file local", "Keep folder _Memory/work local", "Keep folder _Memory local"]);
    }
}
