use super::*;

impl MiraiWindow {
    pub(super) fn upload_on_save_control(&self, preferences: &agent::store::Preferences, cx: &mut Context<Self>) -> AnyElement {
        let on = preferences.upload_on_save;
        h_flex().gap_2().items_center().child(overview::source_chip(false, cx)).child(Switch::new("project-upload-on-save").checked(on).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.upload_on_save = *on;
            agent::store::save_preferences(&preferences);
            cx.notify();
        }))).into_any_element()
    }

    pub(super) fn pull_on_open_control(&self, link: &ProjectLink, preferences: &agent::store::Preferences, cx: &mut Context<Self>) -> AnyElement {
        let effective = link.pull_on_open.unwrap_or_else(|| !preferences.pull_on_open_off);
        let (switch_link, reset_link) = (link.clone(), link.clone());
        let use_global = link.pull_on_open.is_some().then(|| {
            Button::new("project-pull-on-open-global").ghost().h(CONTROL_HEIGHT).label("Use global").on_click(cx.listener(move |this, _, _, cx| {
                let changed = ProjectLink { pull_on_open: None, ..this.project_filters.typed_link(&reset_link, cx) };
                this.save_project_link(changed, cx);
            }))
        });
        h_flex()
            .gap_2()
            .items_center()
            .child(overview::source_chip(link.pull_on_open.is_some(), cx))
            .children(use_global)
            .child(Switch::new("project-pull-on-open").checked(effective).on_click(cx.listener(move |this, on: &bool, _, cx| {
                agent::sounds::play(agent::sounds::Sound::Toggle);
                let changed = ProjectLink { pull_on_open: Some(*on), ..this.project_filters.typed_link(&switch_link, cx) };
                this.save_project_link(changed, cx);
            })))
            .into_any_element()
    }

    pub(super) fn render_project_database(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let data = self.project_filters.data.as_ref().expect("page data loaded");
        let view = cx.entity();
        let folder = row.folder.clone();
        let link = data.link.clone().unwrap_or_else(|| ProjectLink { local_root: folder.clone(), name: short_folder_name(&folder), auto_backup: true, ..Default::default() });
        let connections = data.mysql_connections.clone();
        let connection_name = connections.iter().find(|(id, _)| *id == link.mysql_connection).map(|(_, name)| name.clone());
        let connection_link = link.clone();
        let connection_view = view.clone();
        let connection_picker = Button::new("project-mysql-connection")
            .outline()
            .h(CONTROL_HEIGHT)
            .label(connection_name.clone().unwrap_or_else(|| "None".into()))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu;
                if connections.is_empty() {
                    menu = menu.label("No connections yet: add one in Settings → Databases");
                }
                for (id, name) in connections.iter().cloned().chain(std::iter::once((String::new(), "None".to_string()))) {
                    let view = connection_view.clone();
                    let database = if id == connection_link.mysql_connection { connection_link.database.clone() } else { String::new() };
                    let changed = ProjectLink { mysql_connection: id.clone(), database, ..connection_link.clone() };
                    menu = menu.item(PopupMenuItem::new(name).checked(id == connection_link.mysql_connection).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            if !changed.mysql_connection.is_empty() {
                                this.load_project_databases(changed.mysql_connection.clone(), cx);
                            }
                            this.save_project_link(changed.clone(), cx);
                        })
                    }));
                }
                ui::picker_menu(menu)
            });
        let mut rows = group_box(cx).child(page_row("Connection", "Database connection", connection_picker, true, cx));
        if connection_name.is_some() {
            let listed = self.project_filters.databases.as_ref().filter(|(id, _)| *id == link.mysql_connection).map(|(_, list)| list.clone());
            let (names, note) = match listed {
                None => (Vec::new(), "Loading databases…".to_string()),
                Some(Ok(names)) if names.is_empty() => (Vec::new(), "Loading databases…".to_string()),
                Some(Ok(names)) => (names, String::new()),
                Some(Err(error)) => (Vec::new(), format!("Could not list databases: {error}")),
            };
            let database_link = link.clone();
            let database_picker = Button::new("project-mysql-database")
                .outline()
                .h(CONTROL_HEIGHT)
                .label(if link.database.is_empty() { "Choose…".to_string() } else { link.database.clone() })
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    let mut menu = menu;
                    for name in &names {
                        let view = view.clone();
                        let changed = ProjectLink { database: name.clone(), ..database_link.clone() };
                        menu = menu.item(PopupMenuItem::new(name.clone()).checked(*name == database_link.database).on_click(move |_, _, cx| view.update(cx, |this, cx| this.save_project_link(changed.clone(), cx))));
                    }
                    ui::picker_menu(menu)
                });
            let row = page_row("Database", &note, database_picker, false, cx);
            rows = rows.child(if note.starts_with("Could not") { row.text_color(theme.danger) } else { row });
        }
        page_section("Database", "Database tools in this project use this database when no other is named. Live connections are read-only.", None, rows, cx)
    }

    pub(super) fn render_project_mcp(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let data = self.project_filters.data.as_ref().expect("page data loaded");
        let mut servers = group_box(cx);
        if data.library.is_empty() {
            let add = Button::new("project-mcp-first").outline().h(CONTROL_HEIGHT).label("Open MCP servers").on_click(cx.listener(|this, _, _, cx| this.open_settings(SettingsTab::McpServers, cx)));
            servers = empty_list("plug", "No servers yet.", Some(add.into_any_element()), cx);
        }
        for (index, name) in data.library.iter().enumerate() {
            let folder = row.folder.clone();
            let server = name.clone();
            let on = data.servers_on.contains(name);
            servers = servers.child(page_row(
                name,
                "",
                Switch::new(("project-mcp", index)).checked(on).on_click(cx.listener(move |this, _: &bool, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Toggle);
                    if let Err(error) = crate::project_mcp_sheet::toggle_server(&folder, &server) {
                        this.report_mcp_error(error, cx);
                    }
                    this.reload_project_page(cx);
                })),
                index == 0,
                cx,
            ));
        }
        let mut tools = group_box(cx);
        for (index, group) in agent::worker_mirai_tools::GROUPS.iter().enumerate() {
            let folder = row.folder.clone();
            let group_id = group.id;
            let on = data.groups_on.iter().any(|id| id == group.id);
            tools = tools.child(page_row(
                group.label,
                group.detail,
                Switch::new(("project-mirai-tools", index)).checked(on).on_click(cx.listener(move |this, on: &bool, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Toggle);
                    if let Err(error) = agent::worker_mirai_tools::set_group(&folder, group_id, *on) {
                        this.report_mcp_error(error, cx);
                    }
                    this.reload_project_page(cx);
                })),
                index == 0,
                cx,
            ));
        }
        let defaults_folder = row.folder.clone();
        let use_defaults = (!data.on_defaults).then(|| {
            Button::new("project-mcp-defaults")
                .outline()
                .h(CONTROL_HEIGHT)
                .label("Use defaults")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Err(error) = agent::project_mcp::clear_assigned(&defaults_folder) {
                        this.report_mcp_error(error, cx);
                    }
                    this.reload_project_page(cx);
                }))
                .into_any_element()
        });
        v_flex()
            .gap_6()
            .child(page_section("MCP servers", "Workers and leaders here get exactly the servers switched on.", use_defaults, servers, cx))
            .child(page_section("Mirai tools for workers", "Scoped to this project. Workers never get upload or Mirai settings.", None, tools, cx))
    }

    pub(super) fn render_project_rules_section(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let rules = self.hub.read().project_rules(&row.folder);
        let lines: Vec<&str> = rules.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        let (label, description) = if lines.is_empty() { ("No project rules".to_string(), "Only the global rules go to sessions here.".to_string()) } else { (format!("{} lines", lines.len()), lines[0].to_string()) };
        let folder = row.folder.clone();
        let edit = Button::new("project-rules-edit").outline().h(CONTROL_HEIGHT).label("Edit").on_click(cx.listener(move |this, _, window, cx| this.edit_project_rules(folder.clone(), window, cx)));
        let rows = group_box(cx).child(page_row(&label, &description, edit, true, cx));
        page_section("Worker rules", "Added after the global rules in each new session. Edit opens the project's memory.", None, rows, cx)
    }
}
