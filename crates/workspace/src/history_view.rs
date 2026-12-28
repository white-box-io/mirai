//! "Local history..." in the editor menu: a drawer listing the saved versions of the open file, a diff per version and Restore.

use gpui_kit::component::scroll::ScrollableElement as _;
use std::path::PathBuf;

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use office::side_by_side::{align_lines, count_changes};

use crate::dialogs::dialog_button;
use crate::diff_view::DiffView;
use crate::drawer::{Drawer, list_row, loading_note, state_note};
use crate::local_history::{self, HistoryVersion};
use crate::{MiraiWindow, NoticeExt as _};

struct VersionRow {
    version: HistoryVersion,
    added: usize,
    removed: usize,
}

enum ListState {
    Loading,
    Ready(Vec<VersionRow>),
}

struct HistoryView {
    mirai: WeakEntity<MiraiWindow>,
    path: PathBuf,
    current_text: String,
    state: ListState,
}

struct RestoreFooter {
    mirai: WeakEntity<MiraiWindow>,
    path: PathBuf,
    text: String,
}

impl MiraiWindow {
    /// Copies the saved file into history, off the UI thread.
    pub(crate) fn record_local_history(&mut self, saved: PathBuf, cx: &mut Context<Self>) {
        if agent::store::load_preferences().local_history_off {
            return;
        }
        let project_root = PathBuf::from(&self.project_root);
        cx.background_executor().spawn(async move { local_history::record_version(&project_root, &saved) }).detach();
    }

    pub(crate) fn open_local_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, current_text)) = self.editor_pane.read(cx).active_text(cx) else {
            self.hub.read_notice("Open a file first".to_string());
            return;
        };
        let project_root = PathBuf::from(&self.project_root);
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let mirai = cx.entity().downgrade();
        let view = cx.new(|cx| HistoryView::new(mirai, path, project_root, current_text, cx));
        let drawer = Drawer::new("Local history".to_string(), name, view.into(), cx);
        self.open_drawer(drawer, window, cx);
    }

    fn restore_history_text(&mut self, path: PathBuf, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let still_open = self.editor_pane.read(cx).active_file_path() == Some(path.as_path());
        if !still_open {
            self.hub.read_notice("Open that file again to restore a version".to_string());
            return;
        }
        self.editor_pane.update(cx, |pane, cx| pane.replace_active_text(text, window, cx));
        self.drawer = None;
        self.drawer_stack.clear();
        self.hub.read_notice("Version restored. Save to keep it.".to_string());
        cx.notify();
    }
}

impl HistoryView {
    fn new(mirai: WeakEntity<MiraiWindow>, path: PathBuf, project_root: PathBuf, current_text: String, cx: &mut Context<Self>) -> Self {
        let (list_path, list_text) = (path.clone(), current_text.clone());
        let task = cx.background_executor().spawn(async move {
            local_history::list_versions(&project_root, &list_path)
                .into_iter()
                .map(|version| {
                    let (added, removed) = local_history::read_version(&version).map(|text| count_changes(&align_lines(&text, &list_text))).unwrap_or((0, 0));
                    VersionRow { version, added, removed }
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let rows = task.await;
            let _ = this.update(cx, |this, cx| {
                this.state = ListState::Ready(rows);
                cx.notify();
            });
        })
        .detach();
        Self { mirai, path, current_text, state: ListState::Loading }
    }

    fn open_diff(&mut self, version: HistoryVersion, window: &mut Window, cx: &mut Context<Self>) {
        let Some(old_text) = local_history::read_version(&version) else { return };
        let rows = align_lines(&old_text, &self.current_text);
        let name = self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let subtitle = format!("{name} · {} (before) vs now (after)", relative_time(version.saved_at_millis));
        let diff = cx.new(|cx| DiffView::local(rows, subtitle.clone(), self.mirai.clone(), cx));
        let footer = cx.new(|_| RestoreFooter { mirai: self.mirai.clone(), path: self.path.clone(), text: old_text });
        let (mirai, focus_handle) = (self.mirai.clone(), diff.read(cx).focus_handle());
        window.defer(cx, move |window, cx| {
            let drawer = Drawer::new("Compare version".to_string(), subtitle, diff.into(), cx).footer(footer.into());
            let _ = mirai.update(cx, |mirai, cx| mirai.open_drawer(drawer, window, cx));
            window.focus(&focus_handle, cx);
        });
    }

    fn render_row(&self, index: usize, row: &VersionRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let version = row.version.clone();
        list_row(SharedString::from(format!("history-version-{index}")), false, cx)
            .child(div().flex_1().min_w_0().truncate().child(relative_time(row.version.saved_at_millis)))
            .child(div().flex_none().font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(size_label(row.version.bytes)))
            .child(div().flex_none().font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.green).child(format!("+{}", row.added)))
            .child(div().flex_none().font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.red).child(format!("\u{2212}{}", row.removed)))
            .on_click(cx.listener(move |this, _, window, cx| this.open_diff(version.clone(), window, cx)))
    }
}

impl Render for HistoryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = ::theme::palette(cx).text_muted;
        let body = match &self.state {
            ListState::Loading => loading_note("Loading versions\u{2026}", cx).into_any_element(),
            ListState::Ready(rows) if rows.is_empty() => state_note("clock", "No saved versions yet. One is kept on every save.", None, cx).into_any_element(),
            ListState::Ready(rows) => {
                let items: Vec<AnyElement> = rows.iter().enumerate().map(|(index, row)| self.render_row(index, row, cx).into_any_element()).collect();
                v_flex().px(px(6.)).py(px(4.)).children(items).into_any_element()
            }
        };
        v_flex()
            .size_full()
            .child(div().px(px(14.)).py_2().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("+/- shows what changed from that version to the open file. Click one to compare."))
            .child(div().id("history-list").flex_1().min_h_0().overflow_y_scrollbar().child(body))
    }
}

impl Render for RestoreFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (mirai, path, text) = (self.mirai.clone(), self.path.clone(), self.text.clone());
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child("Replaces the editor text. Nothing is saved until you save."))
            .child(dialog_button("history-restore", "Restore this version").primary().on_click(move |_, window, cx| {
                let (path, text) = (path.clone(), text.clone());
                let _ = mirai.update(cx, |mirai, cx| mirai.restore_history_text(path, text, window, cx));
            }))
    }
}

fn size_label(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}

fn relative_time(saved_at_millis: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0);
    let seconds = now.saturating_sub(saved_at_millis) / 1000;
    match seconds {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86399 => format!("{} h ago", seconds / 3600),
        _ => format!("{} days ago", seconds / 86400),
    }
}
