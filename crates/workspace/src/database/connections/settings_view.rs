use crate::database::prelude::*;
use crate::settings_kit::{CONTROL_HEIGHT, empty_list};

impl MiraiWindow {
    /// Settings → MySQL.
    pub(crate) fn render_mysql_connections(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let connections = office::mysql::load();
        let new_button = Button::new("mysql-new").primary().h(CONTROL_HEIGHT).label("Add database").icon(ui::mirai_icon("plus")).on_click(cx.listener(|this, _, window, cx| {
            this.mysql.fill(&MysqlConnection::default(), window, cx);
            cx.notify();
        }));
        let links = office::connection::links();
        let figures = super::settings_cards::database_figures(&connections, &links, cx);
        let table: AnyElement = if connections.is_empty() {
            let add_first = Button::new("mysql-first").outline().h(CONTROL_HEIGHT).label("Add database").on_click(cx.listener(|this, _, window, cx| {
                this.mysql.fill(&MysqlConnection::default(), window, cx);
                cx.notify();
            }));
            empty_list("database", "No databases yet. Add a local one and a remote (read-only) one.", Some(add_first.into_any_element()), cx).into_any_element()
        } else {
            self.render_database_cards(&connections, &links, cx).into_any_element()
        };
        let inputs = &self.mysql;
        let connectors: Vec<(String, String)> = office::connection::connectors().into_iter().map(|connector| (connector.id, connector.name)).collect();
        let connector_shown = connectors.iter().find(|(id, _)| *id == inputs.connector_id).map(|(_, name)| name.clone()).unwrap_or_else(|| "Pick a connector".into());
        let is_ssh = inputs.method == MysqlMethod::SshExec;
        let is_pipe = inputs.method == MysqlMethod::Pipe;
        let ssl_shown = if inputs.ssl_mode.is_empty() { "Off".to_string() } else { inputs.ssl_mode.clone() };
        let form_title = if inputs.editing.is_some() { "Edit connection" } else { "New connection" };
        let form = ui::kit::settings::settings_card_frame(cx)
            .gap_1()
            .px_4()
            .py_3()
            .child(settings_kit::field("Name", "", Input::new(&inputs.name).h(CONTROL_HEIGHT), cx))
            .child(settings_kit::field(
                "Kind",
                "Remote is read-only",
                h_flex().child(picker("mysql-kind", kind_label(&inputs.kind).into(), vec![("local".into(), "Local".into()), ("live".into(), "Remote (read-only)".into())], |this, value, _| {
                    this.mysql.kind = if value == "live" { MysqlKind::Live } else { MysqlKind::Local };
                }, view.clone())),
                cx,
            ))
            .child(settings_kit::field(
                "Connect by",
                "",
                h_flex().child(picker(
                    "mysql-method",
                    method_label(&inputs.method).into(),
                    vec![("direct".into(), "TCP (host and port)".into()), ("pipe".into(), "Named pipe (Windows)".into()), ("ssh".into(), "Over SSH (server's own mysql)".into())],
                    |this, value, _| {
                        this.mysql.method = match value.as_str() {
                            "pipe" => MysqlMethod::Pipe,
                            "ssh" => MysqlMethod::SshExec,
                            _ => MysqlMethod::Direct,
                        };
                    },
                    view.clone(),
                )),
                cx,
            ))
            .when(is_ssh, |form| {
                form.child(settings_kit::field(
                    "SSH connector",
                    "From Settings → Servers",
                    h_flex().child(picker("mysql-connector", connector_shown.clone(), connectors.clone(), |this, value, _| this.mysql.connector_id = value, view.clone())),
                    cx,
                ))
            })
            .when(!is_ssh && !is_pipe, |form| form.child(settings_kit::field("Host", "", Input::new(&inputs.host).h(CONTROL_HEIGHT), cx)).child(settings_kit::field("Port", "", Input::new(&inputs.port).h(CONTROL_HEIGHT), cx)))
            .when(is_pipe, |form| form.child(settings_kit::field("Pipe name", "", Input::new(&inputs.socket).h(CONTROL_HEIGHT), cx)))
            .child(settings_kit::field("User", "", Input::new(&inputs.user).h(CONTROL_HEIGHT), cx))
            .child(settings_kit::field("Password", if inputs.password_saved { "Saved. Type to replace." } else { "" }, Input::new(&inputs.password).h(CONTROL_HEIGHT), cx))
            .when(!is_ssh, |form| {
                form.child(settings_kit::field(
                    "SSL",
                    "",
                    h_flex().child(picker(
                        "mysql-ssl",
                        ssl_shown.clone(),
                        vec![(String::new(), "Off".into()), ("REQUIRED".into(), "Required".into()), ("VERIFY_CA".into(), "Verify CA".into()), ("VERIFY_IDENTITY".into(), "Verify identity".into())],
                        |this, value, _| this.mysql.ssl_mode = value,
                        view.clone(),
                    )),
                    cx,
                ))
                .when(!inputs.ssl_mode.is_empty(), |form| form.child(settings_kit::field("CA file", "", Input::new(&inputs.ssl_ca).h(CONTROL_HEIGHT), cx)))
            })
            .child(settings_kit::field("Default database", "", Input::new(&inputs.default_database).h(CONTROL_HEIGHT), cx))
            .child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .child(Button::new("mysql-test").outline().h(CONTROL_HEIGHT).label(if inputs.busy { "Testing…" } else { "Test" }).disabled(inputs.busy).on_click(cx.listener(|this, _, window, cx| this.test_mysql(window, cx))))
                    .when(inputs.editing.is_some(), |row| {
                        row.child(Button::new("mysql-delete").ghost().h(CONTROL_HEIGHT).text_color(::theme::palette(cx).red).label("Delete").icon(ui::mirai_icon("trash")).on_click(cx.listener(|this, _, window, cx| {
                            let Some(id) = this.mysql.editing.clone() else { return };
                            let remaining: Vec<MysqlConnection> = office::mysql::load().into_iter().filter(|connection| connection.id != id).collect();
                            this.mysql.output = match office::mysql::save(&remaining) {
                                Ok(()) => {
                                    office::secrets::delete(&office::mysql::mysql_target(&id));
                                    this.mysql.fill(&MysqlConnection::default(), window, cx);
                                    "Deleted.".into()
                                }
                                Err(error) => format!("Could not delete: {error}"),
                            };
                            cx.notify();
                        })))
                    })
                    .child(div().flex_1())
                    .child(Button::new("mysql-save").outline().h(CONTROL_HEIGHT).label("Save").on_click(cx.listener(|this, _, window, cx| {
                        this.mysql.output = match this.mysql.save(window, cx) {
                            Ok(connection) => format!("Saved {}.", connection.name),
                            Err(error) => format!("Could not save: {error}"),
                        };
                        cx.notify();
                    }))),
            )
            .when(!inputs.output.is_empty(), |form| form.child(mono_box(&inputs.output, "mysql-output", cx)));
        v_flex()
            .gap_6()
            .child(ui::kit::settings::settings_page_header("Databases", "MySQL databases Mirai and workers can query. Remote is always read-only; local can run anything.", new_button, cx))
            .child(figures)
            .child(ui::kit::settings::settings_section("Your databases", "", table, cx))
            .child(ui::kit::settings::settings_section(form_title, "", form, cx))
    }

    pub(crate) fn test_mysql(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let connection = match self.mysql.save(window, cx) {
            Ok(connection) => connection,
            Err(error) => {
                self.mysql.output = format!("Could not save: {error}");
                cx.notify();
                return;
            }
        };
        self.mysql.busy = true;
        self.mysql.output = "Connecting…".into();
        let test_key = database_test_key(&connection.id);
        cx.notify();
        let task =cx.background_executor().spawn(async move { office::mysql::test(&connection) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                this.mysql.busy = false;
                this.mysql.output = match outcome {
                    Ok(version) => format!("Connected. MySQL {version}."),
                    Err(error) => format!("Failed: {error:#}"),
                };
                settings_list::remember_test(&test_key, this.mysql.output.starts_with("Connected"), &this.mysql.output);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn test_saved_database(&mut self, connection: MysqlConnection, cx: &mut Context<Self>) {
        let key = database_test_key(&connection.id);
        settings_list::remember_test(&key, true, "Connecting…");
        cx.notify();
        let task = cx.background_executor().spawn(async move { office::mysql::test(&connection) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |_, cx| {
                match outcome {
                    Ok(version) => settings_list::remember_test(&key, true, &format!("Connected. MySQL {version}.")),
                    Err(error) => settings_list::remember_test(&key, false, &format!("Failed: {error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn confirm_delete_database(&mut self, connection: MysqlConnection, used_count: usize, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let palette = ::theme::palette(cx);
            let (view, connection) = (view.clone(), connection.clone());
            let warning = if used_count > 0 { format!("Used by {}. They will lose their database link.", settings_list::plural_projects(used_count)) } else { "Not used by any project.".to_string() };
            dialog
                .title(format!("Delete {}?", connection.name))
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_muted).child(warning))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(Button::new("mysql-delete-cancel").outline().label("Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(Button::new("mysql-delete-confirm").danger().label("Delete").on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            let id = connection.id.clone();
                            view.update(cx, |this, cx| this.delete_database(&id, window, cx));
                        })),
                )
        });
    }

    pub(crate) fn delete_database(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        for link in office::connection::links().into_iter().filter(|link| link.mysql_connection == id) {
            let _ = office::connection::save_link(&office::ProjectLink { mysql_connection: String::new(), database: String::new(), ..link });
        }
        let remaining: Vec<MysqlConnection> = office::mysql::load().into_iter().filter(|connection| connection.id != id).collect();
        self.mysql.output = match office::mysql::save(&remaining) {
            Ok(()) => {
                office::secrets::delete(&office::mysql::mysql_target(id));
                settings_list::forget_test(&database_test_key(id));
                if self.mysql.editing.as_deref() == Some(id) {
                    self.mysql.fill(&MysqlConnection::default(), window, cx);
                }
                "Deleted.".into()
            }
            Err(error) => format!("Could not delete: {error}"),
        };
        cx.notify();
    }

    pub(crate) fn assign_database(&mut self, connection: MysqlConnection, window: &mut Window, cx: &mut Context<Self>) {
        let linked: Vec<String> = office::connection::links().into_iter().filter(|link| link.mysql_connection == connection.id).map(|link| link.local_root).collect();
        let connection_id = connection.id.clone();
        self.open_assign_dialog(format!("Assign {} to projects", connection.name), linked, move |this, picks, cx| this.apply_database_assignment(&connection_id, picks, cx), window, cx);
    }

    pub(crate) fn apply_database_assignment(&mut self, connection_id: &str, picks: Vec<settings_list::AssignPick>, cx: &mut Context<Self>) {
        for pick in picks.into_iter().filter(|pick| pick.selected != pick.was_selected) {
            let existing = office::connection::link_for_project(&pick.folder);
            let outcome = if pick.selected {
                let link = existing.unwrap_or_else(|| office::ProjectLink { local_root: pick.folder.clone(), name: pick.name.to_lowercase().replace(' ', "-"), auto_backup: true, ..Default::default() });
                office::connection::save_link(&office::ProjectLink { mysql_connection: connection_id.to_string(), database: if link.mysql_connection == connection_id { link.database.clone() } else { String::new() }, ..link })
            } else {
                match existing {
                    Some(link) if link.mysql_connection == connection_id => office::connection::save_link(&office::ProjectLink { mysql_connection: String::new(), database: String::new(), ..link }),
                    _ => Ok(()),
                }
            };
            if let Err(error) = outcome {
                self.hub.read().notice.replace(format!("Could not update {}: {error:#}", pick.name));
            }
        }
        cx.notify();
    }

}
