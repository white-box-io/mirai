use crate::database::prelude::*;
use crate::database::pull::format::format_bytes;
use crate::database::pull::jobs::JobKind;
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use office::db_jobs::{ImportOptions, SqlFileSummary, sql_file_summary};
use std::path::PathBuf;

/// What the Import .sql dialog shows and collects.
struct ImportForm {
    file: Option<PathBuf>,
    summary: Option<Result<SqlFileSummary, String>>,
    reading: bool,
    target: Entity<InputState>,
    databases: Vec<String>,
    replace: bool,
    utf8mb4: bool,
    structure_only: bool,
}

fn first_local_connection() -> Option<MysqlConnection> {
    office::mysql::load().into_iter().find(|connection| connection.kind == MysqlKind::Local)
}

fn name_from_file(file: &std::path::Path) -> String {
    let stem = file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    stem.chars().map(|character| if character.is_alphanumeric() || character == '_' { character } else { '_' }).collect()
}

impl ImportForm {
    fn pick_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Import .sql".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(file) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |form, window, cx| form.use_file(file, window, cx));
        })
        .detach();
    }

    fn use_dropped_file(&mut self, dropped: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let sql_file = dropped.paths().iter().find(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("sql")));
        match sql_file {
            Some(file) => self.use_file(file.clone(), window, cx),
            None => {
                self.summary = Some(Err("Drop a .sql file.".into()));
                cx.notify();
            }
        }
    }

    fn use_file(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let suggestion = name_from_file(&file);
        self.target.update(cx, |input, cx| input.set_value(suggestion, window, cx));
        self.file = Some(file.clone());
        self.summary = None;
        self.reading = true;
        let task = cx.background_executor().spawn(async move { sql_file_summary(&file).map_err(|error| format!("{error:#}")) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |form, cx| {
                form.reading = false;
                form.summary = Some(outcome);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn render_summary(&self, cx: &App) -> AnyElement {
        let muted = ::theme::palette(cx).text_muted;
        if self.reading {
            return h_flex().gap_2().items_center().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(ui::spinner(muted)).child("Reading the file…").into_any_element();
        }
        match &self.summary {
            Some(Ok(summary)) => {
                let charset = summary.charset.clone().unwrap_or_else(|| "unknown".into());
                div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(format!("{} · {} tables · charset {charset}", format_bytes(summary.bytes), summary.create_tables)).into_any_element()
            }
            Some(Err(error)) => div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).red).child(error.clone()).into_any_element(),
            None => div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Pick a .sql file (a mysqldump). Nothing is read from live.").into_any_element(),
        }
    }

    fn option_row(&self, id: &'static str, label: &'static str, checked: bool, toggle: fn(&mut ImportForm), cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex().gap_2().items_center().child(Checkbox::new(id).checked(checked).on_click(cx.listener(move |form, _, _, cx| {
            toggle(form);
            cx.notify();
        }))).child(div().text_size(ui::kit::tokens::text_ui(cx)).child(label))
    }

    fn existing_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let target = self.target.clone();
        let databases = self.databases.clone();
        let _ = cx;
        Button::new("import-existing").outline().h(px(28.)).label("Existing…").dropdown_caret(true).disabled(databases.is_empty()).dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu);
            for name in databases.clone() {
                let target = target.clone();
                menu = menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, window, cx| target.update(cx, |input, cx| input.set_value(name.clone(), window, cx))));
            }
            menu
        })
    }
}

impl Render for ImportForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ::theme::palette(cx);
        let file_label = self.file.as_ref().map(|file| file.display().to_string()).unwrap_or_else(|| "No file picked".into());
        let target_name = self.target.read(cx).value().trim().to_string();
        let will_replace = self.replace && self.databases.iter().any(|name| *name == target_name);
        v_flex()
            .id("import-drop")
            .gap_3()
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(::theme::palette(cx).hover))
            .on_drop(cx.listener(|form, dropped: &ExternalPaths, window, cx| form.use_dropped_file(dropped, window, cx)))
            .child(h_flex().gap_2().items_center().child(Button::new("import-pick").outline().h(px(28.)).icon(ui::mirai_icon("file-text")).label("Choose .sql file").on_click(cx.listener(|form, _, window, cx| form.pick_file(window, cx)))).child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(file_label)))
            .child(self.render_summary(cx))
            .child(v_flex().gap_1().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Target local database (existing, or a new name)")).child(h_flex().gap_2().child(div().flex_1().child(Input::new(&self.target).h(px(28.)))).child(self.existing_menu(cx))))
            .child(self.option_row("import-replace", "Replace the database if it exists", self.replace, |form| form.replace = !form.replace, cx))
            .child(self.option_row("import-utf8", "Read the file as utf8mb4 (off = latin1)", self.utf8mb4, |form| form.utf8mb4 = !form.utf8mb4, cx))
            .child(self.option_row("import-structure", "Structure only (skip INSERT rows)", self.structure_only, |form| form.structure_only = !form.structure_only, cx))
            .when(will_replace, |column| column.child(h_flex().gap_2().items_start().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.red).child(ui::mirai_icon("warning").small()).child(format!("{target_name} will be dropped and created again. Its current tables are lost."))))
    }
}

fn fail_with(message: &str, window: &mut Window, cx: &mut App) -> bool {
    window.push_notification(message.to_string(), cx);
    false
}

impl MiraiWindow {
    /// The "Import .sql" dialog. Start queues the import; progress shows in the Pull tab's jobs list.
    pub(crate) fn open_import_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(local) = connection_by_id(&self.mysql.tools.compare.connection).or_else(first_local_connection) else {
            self.mysql.tool_output = "Add a Local connection in Settings first; imports go only into local.".into();
            cx.notify();
            return;
        };
        let view = cx.entity();
        let databases = self.mysql.tools.compare.databases.clone();
        let target = cx.new(|cx| InputState::new(window, cx).placeholder("database_name"));
        let form = cx.new(|_| ImportForm { file: None, summary: None, reading: false, target, databases, replace: false, utf8mb4: true, structure_only: false });
        window.open_dialog(cx, move |dialog, _, _| {
            let (form, view, local) = (form.clone(), view.clone(), local.clone());
            dialog
                .title("Import .sql")
                .w(px(480.))
                .child(form.clone())
                .footer(DialogFooter::new().child(DialogClose::new().child(crate::dialogs::quiet_button("import-cancel", "Cancel"))).child(DialogAction::new().child(crate::dialogs::dialog_button("import-start", "Start import").primary())))
                .on_ok(move |_, window, cx| {
                    let (file, local_db, options) = {
                        let form = form.read(cx);
                        (form.file.clone(), form.target.read(cx).value().trim().to_string(), ImportOptions { replace: form.replace, utf8mb4: form.utf8mb4, structure_only: form.structure_only })
                    };
                    let Some(file) = file else { return fail_with("Choose a .sql file first.", window, cx) };
                    if local_db.is_empty() {
                        return fail_with("Give the target database a name.", window, cx);
                    }
                    let kind = JobKind::Import { local: local.clone(), file, local_db, options };
                    view.update(cx, |this, cx| {
                        this.enqueue_job(kind, cx);
                        this.open_singleton_tab(DatabaseTab::Pull, cx);
                    });
                    true
                })
        });
    }
}
