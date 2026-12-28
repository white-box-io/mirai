//! "Deploy changes": the files that changed locally since Mirai last saw the server copy, as a checklist in a
//! right drawer. Compare shows one file against the server; Upload sends the ticked files (never forced).

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::Connection;
use std::path::PathBuf;
use std::rc::Rc;

use crate::dialogs::dialog_button;
use crate::drawer::{Drawer, loading_note, state_note};
use crate::keymap::DeployChanges;
use crate::server_files::{UploadObserved, UploadObserver};
use crate::{MiraiWindow, NoticeExt as _};

const FOOTER_BUTTON_ID: &str = "deploy-upload";

enum Phase {
    Scanning,
    Failed(String),
    Ready,
    Uploading { done: usize, total: usize },
    Finished { uploaded: usize, problems: usize },
}

struct DeployRow {
    path: PathBuf,
    relative: String,
    is_new: bool,
    size: u64,
    selected: bool,
    result: Option<(bool, String)>,
}

struct DeployView {
    mirai: WeakEntity<MiraiWindow>,
    project_root: String,
    phase: Phase,
    rows: Vec<DeployRow>,
    _scan: Option<Task<()>>,
}

fn format_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KB", bytes as f64 / 1024.),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

/// Files that differ from the server and whose local bytes are not the ones Mirai last saw there, or that are new.
fn scan_changes(connection: &Connection) -> anyhow::Result<Vec<DeployRow>> {
    let checks = office::upload_list::compare_whole_project(connection)?;
    let mut rows: Vec<DeployRow> = checks
        .into_iter()
        .filter(|check| {
            if check.status != office::remote::FileStatus::Modified {
                return true;
            }
            let local_path = connection.local_path(&check.file);
            let last_seen = office::seen::last_seen(connection, &check.remote_path);
            last_seen.is_none() || last_seen != office::remote::local_md5(std::path::Path::new(&local_path))
        })
        .map(|check| {
            let path = PathBuf::from(connection.local_path(&check.file));
            let size = std::fs::metadata(&path).map(|metadata| metadata.len()).unwrap_or(0);
            DeployRow { path, relative: check.file, is_new: check.status == office::remote::FileStatus::LocalOnly, size, selected: true, result: None }
        })
        .collect();
    let kept: Vec<PathBuf> = office::upload_list::without_kept_local(connection, rows.iter().map(|row| row.path.clone()).collect());
    rows.retain(|row| kept.contains(&row.path));
    rows.sort_by(|left, right| left.relative.to_lowercase().cmp(&right.relative.to_lowercase()));
    Ok(rows)
}

impl DeployView {
    fn new(mirai: WeakEntity<MiraiWindow>, project_root: String) -> Self {
        Self { mirai, project_root, phase: Phase::Scanning, rows: Vec::new(), _scan: None }
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        let Some(connection) = office::connection_for(&self.project_root) else {
            self.phase = Phase::Failed("This folder is not linked to a server".to_string());
            cx.notify();
            return;
        };
        self.phase = Phase::Scanning;
        self.rows.clear();
        let work = cx.background_executor().spawn(async move { scan_changes(&connection) });
        self._scan = Some(cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |view, cx| {
                match outcome {
                    Ok(rows) => {
                        view.rows = rows;
                        view.phase = Phase::Ready;
                    }
                    Err(error) => view.phase = Phase::Failed(format!("Server check failed: {error:#}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        self.rows.iter().filter(|row| row.selected).map(|row| row.path.clone()).collect()
    }

    fn can_upload(&self) -> bool {
        matches!(self.phase, Phase::Ready) && self.rows.iter().any(|row| row.selected)
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get_mut(index) {
            row.selected = !row.selected;
            cx.notify();
        }
    }

    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        let select = !self.rows.iter().all(|row| row.selected);
        self.rows.iter_mut().for_each(|row| row.selected = select);
        cx.notify();
    }

    fn start_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.selected_paths();
        if paths.is_empty() || !self.can_upload() {
            return;
        }
        let total = paths.len();
        let deploy = cx.entity().downgrade();
        let observer: UploadObserver = Rc::new(move |event, cx| {
            let _ = deploy.update(cx, |view, cx| view.on_upload_event(event, cx));
        });
        let deploy_view = cx.entity().downgrade();
        let upload_paths = paths.clone();
        let proceed: crate::upload_check::Proceed = Rc::new(move |force, mirai, window, mirai_cx| {
            let _ = deploy_view.update(mirai_cx, |view, cx| {
                view.phase = Phase::Uploading { done: 0, total };
                cx.notify();
            });
            mirai.upload_list_observed(upload_paths.clone(), force, Some(observer.clone()), window, mirai_cx);
        });
        let _ = self.mirai.update(cx, |mirai, mirai_cx| {
            if paths.iter().any(|path| mirai.refuse_unsaved(path, mirai_cx)) {
                return;
            }
            mirai.preflight_upload(paths, crate::upload_check::PreflightMode::BlockOnly, proceed, window, mirai_cx);
        });
    }

    fn on_upload_event(&mut self, event: UploadObserved, cx: &mut Context<Self>) {
        match event {
            UploadObserved::File { path, uploaded, note } => {
                if let Some(row) = self.rows.iter_mut().find(|row| row.path == path) {
                    row.result = Some((uploaded, note));
                }
                if let Phase::Uploading { done, .. } = &mut self.phase {
                    *done += 1;
                }
            }
            UploadObserved::Finished { uploaded, problems } => self.phase = Phase::Finished { uploaded, problems },
        }
        cx.notify();
    }

    fn compare(&self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.mirai.update(cx, |mirai, mirai_cx| mirai.diff_with_server(path, window, mirai_cx));
    }

    fn status_line(&self) -> Option<String> {
        match &self.phase {
            Phase::Scanning => Some("Comparing with the server…".to_string()),
            Phase::Uploading { done, total } => Some(format!("Uploading {done} of {total}…")),
            Phase::Finished { uploaded, problems } if *problems == 0 => Some(format!("Done: {uploaded} file(s) uploaded and verified")),
            Phase::Finished { uploaded, problems } => Some(format!("{uploaded} uploaded, {problems} skipped or failed (reasons are on the rows)")),
            _ => None,
        }
    }

    fn render_row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let row = &self.rows[index];
        let path = row.path.clone();
        let editable = matches!(self.phase, Phase::Ready);
        let (status, status_color) = match (&row.result, row.is_new) {
            (Some((true, _)), _) => ("uploaded".to_string(), palette.green),
            (Some((false, note)), _) => (note.clone(), palette.red),
            (None, true) => ("new".to_string(), palette.green),
            (None, false) => ("modified".to_string(), palette.amber),
        };
        h_flex()
            .id(("deploy-row", index))
            .gap_2()
            .px_3()
            .h(px(34.))
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(Checkbox::new(("deploy-check", index)).checked(row.selected).disabled(!editable).on_click(cx.listener(move |this, _, _, cx| this.toggle(index, cx))))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text).child(row.relative.clone()))
            .child(div().max_w(px(160.)).truncate().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(status_color).child(status))
            .child(div().w(px(64.)).flex_none().text_right().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(::theme::CODE_FONT).text_color(palette.text_muted).child(format_size(row.size)))
            .when(!row.is_new, |line| {
                line.child(Button::new(("deploy-compare", index)).ghost().h(px(26.)).label("Compare").on_click(cx.listener(move |this, _, window, cx| this.compare(path.clone(), window, cx))))
            })
            .into_any_element()
    }
}

impl Render for DeployView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ::theme::palette(cx);
        let all_selected = !self.rows.is_empty() && self.rows.iter().all(|row| row.selected);
        let some_selected = self.rows.iter().any(|row| row.selected);
        let editable = matches!(self.phase, Phase::Ready);
        let total_size: u64 = self.rows.iter().filter(|row| row.selected).map(|row| row.size).sum();
        let mut body = v_flex().w_full();
        if let Some(line) = self.status_line() {
            body = body.child(if matches!(self.phase, Phase::Scanning) { loading_note(line, cx) } else { div().px_4().py_2().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_muted).child(line) });
        }
        if let Phase::Failed(message) = &self.phase {
            let retry = dialog_button("deploy-retry", "Retry").outline().on_click(cx.listener(|this, _, _, cx| this.scan(cx)));
            body = body.child(state_note("warning", message.clone(), Some(retry.into_any_element()), cx));
        }
        if matches!(self.phase, Phase::Ready) && self.rows.is_empty() {
            let rescan = dialog_button("deploy-empty-rescan", "Rescan").outline().on_click(cx.listener(|this, _, _, cx| this.scan(cx)));
            body = body.child(state_note("check-circle", "Nothing to deploy: the server matches your local files.", Some(rescan.into_any_element()), cx));
        }
        if !self.rows.is_empty() {
            let header = h_flex()
                .gap_2()
                .px_3()
                .h(px(34.))
                .items_center()
                .border_b_1()
                .border_color(palette.line)
                .child(Checkbox::new("deploy-check-all").checked(all_selected).indeterminate(!all_selected && some_selected).disabled(!editable).on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx))))
                .child(div().flex_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(format!("{} changed file(s), {} selected", self.rows.len(), format_size(total_size))));
            body = body.child(header);
            for index in 0..self.rows.len() {
                body = body.child(self.render_row(index, cx));
            }
        }
        div().id("deploy-body").size_full().overflow_y_scrollbar().child(body)
    }
}

struct DeployFooter {
    view: Entity<DeployView>,
    _view_subscription: Subscription,
}

impl Render for DeployFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view.read(cx);
        let can_upload = view.can_upload();
        let scanning = matches!(view.phase, Phase::Scanning | Phase::Uploading { .. });
        let count = view.rows.iter().filter(|row| row.selected).count();
        let label = if count == 1 { "Upload 1 file".to_string() } else { format!("Upload {count} files") };
        let rescan_view = self.view.clone();
        let upload_view = self.view.clone();
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .justify_end()
            .child(dialog_button("deploy-rescan", "Rescan").outline().disabled(scanning).on_click(move |_, _, cx| rescan_view.update(cx, |view, cx| view.scan(cx))))
            .child(dialog_button(FOOTER_BUTTON_ID, label).primary().disabled(!can_upload).on_click(move |_, window, cx| upload_view.update(cx, |view, cx| view.start_upload(window, cx))))
    }
}

impl MiraiWindow {
    pub(crate) fn on_deploy_changes(&mut self, _: &DeployChanges, window: &mut Window, cx: &mut Context<Self>) {
        self.open_deploy_drawer(window, cx);
    }

    pub(crate) fn open_deploy_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project_root = self.project_root.clone();
        let Some(connection) = office::connection_for(&project_root) else {
            self.hub.read_notice("This folder is not linked to a server".to_string());
            cx.notify();
            return;
        };
        let mirai = cx.entity().downgrade();
        let view = cx.new(|_| DeployView::new(mirai, project_root));
        view.update(cx, |view, cx| view.scan(cx));
        let footer = cx.new(|cx| DeployFooter { view: view.clone(), _view_subscription: cx.observe(&view, |_, _, cx| cx.notify()) });
        let subtitle = format!("{}@{}:{}", connection.user, connection.host, connection.remote_root);
        let drawer = Drawer::new("Deploy changes".into(), subtitle, view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }
}
