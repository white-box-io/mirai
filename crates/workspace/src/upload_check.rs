//! The check before an upload: is the live copy still the one we last pulled? Unchanged: a short confirm in the
//! right drawer (files and +N -M). Changed: a blocking drawer with Compare, Upload anyway and Cancel.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::live_guard::PreflightRow;
use std::path::PathBuf;
use std::rc::Rc;

use crate::{MiraiWindow, NoticeExt as _};
use crate::drawer::Drawer;

/// Called when the upload may go ahead; the flag is "force".
pub(crate) type Proceed = Rc<dyn Fn(bool, &mut MiraiWindow, &mut Window, &mut Context<MiraiWindow>)>;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PreflightMode {
    /// Unchanged live copy: confirm in the drawer first.
    Confirm,
    /// Unchanged live copy: go straight on (the caller already confirmed).
    BlockOnly,
    /// Upload on save: go straight on; when the live copy changed, only a notification.
    SaveGate,
}

struct UploadCheckView {
    mirai: WeakEntity<MiraiWindow>,
    rows: Vec<PreflightRow>,
    proceed: Proceed,
}

impl UploadCheckView {
    fn blocked(&self) -> bool {
        self.rows.iter().any(|row| row.live_changed)
    }

    fn compare(&self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.mirai.update(cx, |mirai, mirai_cx| mirai.diff_with_server(path, window, mirai_cx));
    }

    fn compare_first_changed(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter().find(|row| row.live_changed) {
            self.compare(row.path.clone(), window, cx);
        }
    }

    fn cancel(&self, cx: &mut Context<Self>) {
        let _ = self.mirai.update(cx, |mirai, mirai_cx| mirai.close_drawer(mirai_cx));
    }

    fn go(&self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let proceed = self.proceed.clone();
        let _ = self.mirai.update(cx, |mirai, mirai_cx| {
            mirai.close_drawer(mirai_cx);
            proceed(force, mirai, window, mirai_cx);
        });
    }

    fn summary(&self) -> String {
        let (added, removed) = self.rows.iter().fold((0, 0), |(added, removed), row| (added + row.added, removed + row.removed));
        let count = self.rows.len();
        let files = if count == 1 { "1 file".to_string() } else { format!("{count} files") };
        if self.blocked() {
            let changed = self.rows.iter().filter(|row| row.live_changed).count();
            return format!("The live copy changed since your last pull ({changed} of {files}). Nothing was uploaded.");
        }
        format!("{files}, +{added} \u{2212}{removed}")
    }

    fn render_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let row = &self.rows[index];
        let path = row.path.clone();
        h_flex()
            .id(("upload-check-row", index))
            .gap_2()
            .px_3()
            .h(px(34.))
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).child(row.relative.clone()))
            .when(row.live_changed, |line| line.child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.warning).child("live changed")))
            .when(row.is_new, |line| line.child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.success).child("new")))
            .child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.success).child(format!("+{}", row.added)))
            .child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.danger).child(format!("\u{2212}{}", row.removed)))
            .when(!row.is_new, |line| line.child(Button::new(("upload-check-compare", index)).ghost().label("Compare").on_click(cx.listener(move |this, _, window, cx| this.compare(path.clone(), window, cx)))))
            .into_any_element()
    }
}

impl Render for UploadCheckView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let summary_color = if self.blocked() { theme.warning } else { theme.muted_foreground };
        let mut body = v_flex().w_full().child(div().px_4().py_2().text_size(ui::kit::tokens::text_ui(cx)).text_color(summary_color).child(self.summary()));
        for index in 0..self.rows.len() {
            body = body.child(self.render_row(index, cx));
        }
        div().id("upload-check-body").size_full().overflow_y_scrollbar().child(body)
    }
}

struct UploadCheckFooter {
    view: Entity<UploadCheckView>,
}

impl Render for UploadCheckFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (blocked, count) = {
            let view = self.view.read(cx);
            (view.blocked(), view.rows.len())
        };
        let (cancel_view, compare_view, go_view) = (self.view.clone(), self.view.clone(), self.view.clone());
        let label = if count == 1 { "Upload 1 file".to_string() } else { format!("Upload {count} files") };
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .justify_end()
            .child(Button::new("upload-check-cancel").label("Cancel").outline().on_click(move |_, _, cx| cancel_view.update(cx, |view, cx| view.cancel(cx))))
            .when(blocked, |footer| footer.child(Button::new("upload-check-compare-all").label("Compare").outline().on_click(move |_, window, cx| compare_view.update(cx, |view, cx| view.compare_first_changed(window, cx)))))
            .child(if blocked {
                Button::new("upload-check-anyway").label("Upload anyway").danger().on_click(move |_, window, cx| go_view.update(cx, |view, cx| view.go(true, window, cx)))
            } else {
                Button::new("upload-check-go").label(label).primary().on_click(move |_, window, cx| go_view.update(cx, |view, cx| view.go(false, window, cx)))
            })
    }
}

impl MiraiWindow {
    /// Check, then upload `paths` (not forced unless the user picks Upload anyway).
    pub(crate) fn upload_after_check(&mut self, paths: Vec<PathBuf>, mode: PreflightMode, window: &mut Window, cx: &mut Context<Self>) {
        let upload_paths = paths.clone();
        let proceed: Proceed = Rc::new(move |force, mirai, window, cx| mirai.upload_list(upload_paths.clone(), force, window, cx));
        self.preflight_upload(paths, mode, proceed, window, cx);
    }

    /// Checks the live copy of `paths` off the UI thread, then confirms, blocks or goes straight on (see `PreflightMode`).
    pub(crate) fn preflight_upload(&mut self, paths: Vec<PathBuf>, mode: PreflightMode, proceed: Proceed, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = paths.first().and_then(|path| office::connection_for(&path.to_string_lossy())) else {
            self.hub.read_notice("This folder is not linked to a server".to_string());
            cx.notify();
            return;
        };
        let files: Vec<String> = paths.iter().map(|path| path.to_string_lossy().into_owned()).collect();
        let subtitle = format!("{}@{}:{}", connection.user, connection.host, connection.remote_root);
        let work = cx.background_executor().spawn(async move { office::live_guard::upload_preflight(&connection, &files) });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            let _ = this.update_in(cx, |this, window, cx| this.after_preflight(outcome, mode, subtitle, proceed, window, cx));
        })
        .detach();
    }

    fn after_preflight(&mut self, outcome: anyhow::Result<Vec<PreflightRow>>, mode: PreflightMode, subtitle: String, proceed: Proceed, window: &mut Window, cx: &mut Context<Self>) {
        let rows = match outcome {
            Ok(rows) => rows,
            Err(error) => {
                self.hub.read_notice(format!("Server check failed: {error:#}"));
                crate::editor_split_upload::finish_upload_status(false);
                cx.notify();
                return;
            }
        };
        let blocked = rows.iter().any(|row| row.live_changed);
        if !blocked && mode != PreflightMode::Confirm {
            proceed(false, self, window, cx);
            return;
        }
        if blocked && mode == PreflightMode::SaveGate {
            let names = rows.iter().filter(|row| row.live_changed).map(|row| row.relative.clone()).collect::<Vec<_>>().join(", ");
            self.hub.read_notice(format!("Not uploaded: the live copy of {names} changed. Compare, then upload from the server chip."));
            crate::editor_split_upload::finish_upload_status(false);
            cx.notify();
            return;
        }
        let title = if blocked { "Live copy changed" } else { "Upload to the server" };
        let mirai = cx.entity().downgrade();
        let view = cx.new(|_| UploadCheckView { mirai, rows, proceed });
        let footer = cx.new(|_| UploadCheckFooter { view: view.clone() });
        let drawer = Drawer::new(title.into(), subtitle, view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }
}
