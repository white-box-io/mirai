use super::*;

/// A Details line, same size as the Overview lines: label, muted value, control on the right.
fn details_line(label: &'static str, value: String, control: impl IntoElement, first: bool, cx: &App) -> Div {
    use ui::kit::tokens::{border, foreground, foreground_secondary, space, text_ui};
    h_flex()
        .w_full()
        .gap(space(3.))
        .px(space(4.))
        .h(px(52.))
        .items_center()
        .when(!first, |row| row.border_t_1().border_color(border(cx)))
        .child(div().w(px(170.)).flex_none().text_size(text_ui(cx)).text_color(foreground(cx)).child(label))
        .child(div().flex_1().min_w_0().text_size(text_ui(cx)).text_color(foreground_secondary(cx)).truncate().child(value))
        .child(h_flex().flex_none().items_center().child(control))
}

impl MiraiWindow {
    pub(crate) fn render_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = self.project_rows();
        let chosen_folder = self
            .project_filters
            .chosen
            .clone()
            .filter(|folder| rows.iter().any(|row| &row.folder == folder))
            .or_else(|| rows.iter().find(|row| row.selected && !row.archived).map(|row| row.folder.clone()))
            .or_else(|| rows.iter().find(|row| !row.archived).map(|row| row.folder.clone()));
        let Some(chosen_folder) = chosen_folder else {
            let new_project = Button::new("project-first").primary().h(CONTROL_HEIGHT).label("New project").on_click(cx.listener(|this, _, window, cx| this.open_new_project(window, cx)));
            let add_folder = Button::new("project-first-folder").outline().h(CONTROL_HEIGHT).label("Add existing folder").on_click(cx.listener(|this, _, _, cx| this.pick_project_folder(cx)));
            let buttons = h_flex().flex_wrap().justify_center().gap_2().child(new_project).child(add_folder).into_any_element();
            let empty = v_flex().child(empty_list("folder", "No projects yet.", Some(buttons), cx));
            return self.render_projects_layout(&rows, None, empty, cx);
        };
        let Some(row) = rows.iter().find(|row| row.folder == chosen_folder) else {
            return self.render_projects_layout(&rows, None, v_flex(), cx);
        };
        let page_ready = self.project_filters.data.as_ref().is_some_and(|data| data.folder == chosen_folder);
        if !page_ready {
            if self.project_filters.loading_folder.as_deref() != Some(chosen_folder.as_str()) {
                self.start_project_page_load(chosen_folder.clone(), cx);
            }
            let loading = v_flex().child(ui::muted_row("Loading…", cx).py_4());
            return self.render_projects_layout(&rows, Some(row), loading, cx);
        }
        if std::mem::take(&mut self.project_filters.inputs_stale) {
            let link = self.project_filters.data.as_ref().and_then(|data| data.link.clone());
            self.project_filters.fill_link_inputs(link.as_ref(), window, cx);
        }
        let body = match self.project_filters.tab {
            ProjectTab::Overview => v_flex().gap_8().child(self.render_project_overview(row, cx)).child(self.render_project_general(row, cx)),
            ProjectTab::Connections => v_flex().gap_8().child(self.render_project_remote(row, cx)).child(self.render_project_database(row, cx)).child(self.render_project_mcp(row, cx)),
            ProjectTab::AiRules => v_flex().gap_8().child(self.render_project_model(row, cx)).child(self.render_project_rules_section(row, cx)),
            ProjectTab::Memory => v_flex().gap_8().child(self.render_project_lessons(row, cx)).child(self.render_project_templates(row, cx)),
            ProjectTab::Checks => self.render_project_checks(row, cx),
        };
        let detail = v_flex().gap_5().child(self.render_project_head(&rows, row, cx)).child(self.render_project_tabs(cx)).child(body);
        self.render_projects_layout(&rows, Some(row), detail, cx)
    }

    pub(super) fn render_project_general(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let open_folder = row.folder.clone();
        let select_folder = row.folder.clone();
        let selected = row.selected;
        let (rename_folder, rename_name) = (row.folder.clone(), row.name.clone());
        let rename = Button::new("project-rename").ghost().h(CONTROL_HEIGHT).icon(ui::mirai_icon("pencil")).label("Rename").on_click(cx.listener(move |this, _, window, cx| this.open_rename_project(rename_folder.clone(), rename_name.clone(), window, cx)));
        let open = Button::new("project-details-open").ghost().h(CONTROL_HEIGHT).icon(ui::mirai_icon("folder")).label("Open").on_click(move |_, _, cx| cx.open_with_system(std::path::Path::new(&open_folder)));
        let default_switch = Switch::new("project-default").checked(selected).on_click(cx.listener(move |this, on: &bool, _, _| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            if *on {
                this.hub.send(HubCall::Project(ProjectCall::Select { folder: select_folder.clone() }));
            }
        }));
        let rows = group_box(cx)
            .child(details_line("Name", row.name.clone(), rename, true, cx))
            .child(details_line("Folder", row.folder.clone(), open, false, cx))
            .child(details_line("Default project", "New worker threads open here.".to_string(), default_switch, false, cx));
        v_flex().gap_2().child(ui::kit::settings::settings_section_label("Details", cx)).child(rows)
    }

    pub(super) fn render_project_remote(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let data = self.project_filters.data.as_ref().expect("page data loaded");
        let view = cx.entity();
        let folder = row.folder.clone();
        let link = data.link.clone().unwrap_or_else(|| ProjectLink { local_root: folder.clone(), name: short_folder_name(&folder), auto_backup: true, ..Default::default() });
        let connector = data.connectors.iter().find(|connector| connector.id == link.connector_id).cloned();
        let connectors = data.connectors.clone();
        let picker_link = link.clone();
        let linked = connector.is_some();
        let unlink_folder = folder.clone();
        let server_picker = Button::new("project-server")
            .outline()
            .h(CONTROL_HEIGHT)
            .label(connector.as_ref().map(|connector| connector.name.clone()).unwrap_or_else(|| "Choose a server".into()))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu;
                if connectors.is_empty() {
                    menu = menu.label("No servers yet: add one in Settings → Servers");
                }
                for connector in &connectors {
                    let view = view.clone();
                    let changed = ProjectLink { connector_id: connector.id.clone(), ..picker_link.clone() };
                    let label = format!("{}  ({})", connector.name, crate::connectors_view::login_summary(connector));
                    menu = menu.item(PopupMenuItem::new(label).checked(connector.id == picker_link.connector_id).on_click(move |_, _, cx| view.update(cx, |this, cx| this.save_project_link(changed.clone(), cx))));
                }
                let connectors_view = view.clone();
                menu = menu.separator().item(PopupMenuItem::new("Manage servers…").on_click(move |_, _, cx| connectors_view.update(cx, |this, cx| this.open_settings(SettingsTab::Connectors, cx))));
                if linked {
                    let unlink_view = view.clone();
                    let unlink_folder = unlink_folder.clone();
                    menu = menu.item(PopupMenuItem::new("Unlink server").on_click(move |_, _, cx| unlink_view.update(cx, |this, cx| this.unlink_project_server(unlink_folder.clone(), cx))));
                }
                ui::picker_menu(menu)
            });
        let import_folder = folder.clone();
        let import = data.has_vscode_config.then(|| {
            Button::new("project-server-import").ghost().h(CONTROL_HEIGHT).label("Import from .vscode").on_click(cx.listener(move |this, _, _, cx| this.import_project_server(import_folder.clone(), cx))).into_any_element()
        });
        let description = "Where this project lives on the server. Pull, compare and upload use it.";
        let Some(connector) = connector else {
            let rows = group_box(cx).child(page_row("Server", "Pick a server to pull, compare, back up and upload.", server_picker, true, cx));
            return page_section("Remote server", description, import, rows, cx);
        };
        let (status, status_color) = match &self.project_filters.server_test {
            Some((ok, text)) => (text.clone(), if *ok { theme.muted_foreground } else { theme.danger }),
            None => (format!("{} · {}@{}", crate::connectors_view::login_summary(&connector), connector.user, connector.host), theme.muted_foreground),
        };
        let test_link = link.clone();
        let test = Button::new("project-server-test").ghost().h(CONTROL_HEIGHT).label("Test").on_click(cx.listener(move |this, _, _, cx| this.test_project_server(test_link.clone(), cx)));
        let filters = &self.project_filters;
        let typed = filters.typed_link(&link, cx);
        let changed = typed.remote_root != link.remote_root || typed.backup_root != link.backup_root || typed.ignore != link.ignore;
        let save = changed.then(|| {
            let saved_link = link.clone();
            Button::new("project-server-save").primary().h(CONTROL_HEIGHT).label("Save").on_click(cx.listener(move |this, _, _, cx| {
                let typed = this.project_filters.typed_link(&saved_link, cx);
                this.save_project_link(typed, cx);
            }))
        });
        let input = |input: &Entity<InputState>| div().w(px(300.)).max_w_full().child(Input::new(input).h(CONTROL_HEIGHT));
        let (backup_link, lock_link) = (link.clone(), link.clone());
        let preferences = agent::store::load_preferences();
        let upload_control = self.upload_on_save_control(&preferences, cx);
        let server_row = h_flex()
            .gap_4()
            .px_4()
            .py_2()
            .min_h(px(52.))
            .items_center()
            .child(v_flex().flex_1().min_w_0().gap_0p5().child(div().text_size(ui::kit::tokens::text_ui(cx)).child("Server")).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(status_color).truncate().child(status)))
            .child(h_flex().flex_none().gap_2().items_center().child(test).child(server_picker));
        let rows = group_box(cx)
            .child(server_row)
            .child(page_row("Remote root", "", input(&filters.remote_root), false, cx))
            .child(page_row("Backup folder", "", input(&filters.backup_root), false, cx))
            .child(page_row("Ignore", "Names or paths, comma separated. Never uploaded or pulled. Start with / for the project root only (/index.php).", input(&filters.ignore), false, cx))
            .child(page_row(
                "Back up before each task",
                "Copies a worker's owned files before it starts.",
                Switch::new("project-auto-backup").checked(link.auto_backup).on_click(cx.listener(move |this, on: &bool, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Toggle);
                    let changed = ProjectLink { auto_backup: *on, ..this.project_filters.typed_link(&backup_link, cx) };
                    this.save_project_link(changed, cx);
                })),
                false,
                cx,
            ))
            .child(page_row("Upload on save (all projects)", "Applies to every project, not just this one: uploads a linked file after each save.", upload_control, false, cx))
            .child(page_row("Pull and back up files when opened", "Opening a linked file pulls the live copy and backs up the old one.", self.pull_on_open_control(&link, &preferences, cx), false, cx))
            .child(page_row(
                "Lock uploads",
                "Tasks list their files and each must match the server.",
                Switch::new("project-upload-lock").checked(link.office_lock).on_click(cx.listener(move |this, on: &bool, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Toggle);
                    let changed = ProjectLink { office_lock: *on, ..this.project_filters.typed_link(&lock_link, cx) };
                    this.save_project_link(changed, cx);
                })),
                false,
                cx,
            ));
        let actions = h_flex().gap_2().children(import).children(save).into_any_element();
        page_section("Remote server", description, Some(actions), rows, cx)
    }
}
