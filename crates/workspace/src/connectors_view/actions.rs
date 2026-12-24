use super::*;

impl MiraiWindow {
    pub(super) fn server_menu(&self, index: usize, connector: Connector, used_count: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        Button::new(("server-menu", index)).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("more")).tooltip("Server actions").dropdown_menu(move |menu, _, _| {
            let (edit_view, test_view, copy_view, command_view, delete_view, terminal_view) = (view.clone(), view.clone(), view.clone(), view.clone(), view.clone(), view.clone());
            let (edit, test, copy, command, delete, terminal) = (connector.clone(), connector.clone(), connector.clone(), connector.clone(), connector.clone(), connector.clone());
            menu.item(PopupMenuItem::new("Open terminal").on_click(move |_, window, cx| terminal_view.update(cx, |this, cx| this.open_connector_terminal(terminal.clone(), window, cx))))
                .item(PopupMenuItem::new("Edit").on_click(move |_, window, cx| edit_view.update(cx, |this, cx| this.open_connector_sheet(edit.clone(), window, cx))))
                .item(PopupMenuItem::new("Test connection").on_click(move |_, _, cx| test_view.update(cx, |this, cx| this.test_saved_server(test.clone(), cx))))
                .item(PopupMenuItem::new("Duplicate").on_click(move |_, _, cx| copy_view.update(cx, |this, cx| this.duplicate_server(&copy, cx))))
                .item(PopupMenuItem::new("Copy as SSH command").on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(ssh_command(&command)));
                    command_view.update(cx, |this, _| this.hub.read().notice.replace("SSH command copied".to_string()));
                }))
                .separator()
                .item(PopupMenuItem::new("Delete").on_click(move |_, window, cx| delete_view.update(cx, |this, cx| this.confirm_delete_server(delete.clone(), used_count, window, cx))))
        })
    }

    pub(super) fn assign_server(&mut self, connector: Connector, window: &mut Window, cx: &mut Context<Self>) {
        let linked: Vec<String> = office::connection::links().into_iter().filter(|link| link.connector_id == connector.id).map(|link| link.local_root).collect();
        let connector_id = connector.id.clone();
        self.open_assign_dialog(format!("Assign {} to projects", connector.name), linked, move |this, picks, cx| this.apply_server_assignment(&connector_id, picks, cx), window, cx);
    }

    pub(super) fn apply_server_assignment(&mut self, connector_id: &str, picks: Vec<AssignPick>, cx: &mut Context<Self>) {
        for pick in picks.into_iter().filter(|pick| pick.selected != pick.was_selected) {
            let existing = office::connection::link_for_project(&pick.folder);
            let outcome = if pick.selected {
                let link = existing.unwrap_or_else(|| office::ProjectLink { local_root: pick.folder.clone(), name: pick.name.to_lowercase().replace(' ', "-"), auto_backup: true, ..Default::default() });
                office::connection::save_link(&office::ProjectLink { connector_id: connector_id.to_string(), ..link })
            } else {
                match existing {
                    Some(link) if link.connector_id == connector_id => office::connection::save_link(&office::ProjectLink { connector_id: String::new(), ..link }),
                    _ => Ok(()),
                }
            };
            if let Err(error) = outcome {
                self.hub.read().notice.replace(format!("Could not update {}: {error:#}", pick.name));
            }
        }
        cx.notify();
    }

    pub(super) fn test_saved_server(&mut self, connector: Connector, cx: &mut Context<Self>) {
        let key = test_key(&connector.id);
        remember_test(&key, true, "Connecting…");
        cx.notify();
        let connection = Connection::for_connector(&connector);
        let work = cx.background_executor().spawn(async move { office::remote::test_connection(&connection) });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |_, cx| {
                match outcome {
                    Ok(message) => remember_test(&key, true, &message),
                    Err(error) => remember_test(&key, false, &format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn duplicate_server(&mut self, connector: &Connector, cx: &mut Context<Self>) {
        let copy = Connector { id: String::new(), name: format!("{} copy", connector.name), ..connector.clone() };
        match office::connection::save_connector(&copy) {
            Ok(_) => self.hub.read().notice.replace("Server duplicated. Type the password again if it uses one.".to_string()),
            Err(error) => self.hub.read().notice.replace(format!("Could not duplicate: {error:#}")),
        };
        cx.notify();
    }

    pub(super) fn confirm_delete_server(&mut self, connector: Connector, used_count: usize, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let (view, connector) = (view.clone(), connector.clone());
            let warning = if used_count > 0 { format!("Used by {}. They will lose their server link; files stay.", plural_projects(used_count)) } else { "Not used by any project.".to_string() };
            dialog
                .title(format!("Delete {}?", connector.name))
                .child(div().text_sm().text_color(theme.muted_foreground).child(warning))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(Button::new("server-delete-cancel").outline().label("Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(Button::new("server-delete-confirm").danger().label("Delete").on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            let connector = connector.clone();
                            view.update(cx, |this, cx| this.delete_server(&connector, cx));
                        })),
                )
        });
    }

    pub(super) fn delete_server(&mut self, connector: &Connector, cx: &mut Context<Self>) {
        for link in office::connection::links().into_iter().filter(|link| link.connector_id == connector.id) {
            let _ = office::connection::save_link(&office::ProjectLink { connector_id: String::new(), ..link });
        }
        match office::connection::remove_connector(&connector.id) {
            Ok(()) => settings_list::forget_test(&test_key(&connector.id)),
            Err(error) => {
                self.hub.read().notice.replace(format!("Could not delete: {error:#}"));
            }
        }
        cx.notify();
    }

    pub(super) fn import_ssh_config(&mut self, cx: &mut Context<Self>) {
        let config_path = paths::home_dir().join(".ssh").join("config");
        let Ok(text) = std::fs::read_to_string(&config_path) else {
            self.hub.read().notice.replace(format!("No SSH config at {}", config_path.display()));
            return;
        };
        let (mut added, mut skipped) = (0, 0);
        for server in crate::ssh_import::ssh_config_servers(&text) {
            let known = office::connection::connectors();
            let duplicate = known.iter().any(|existing| existing.host == server.host && existing.user == server.user && existing.port == server.port);
            if duplicate {
                skipped += 1;
            } else if office::connection::save_connector(&server).is_ok() {
                added += 1;
            }
        }
        self.hub.read().notice.replace(format!("Imported {added} SSH servers ({skipped} already there)"));
        cx.notify();
    }

    pub(super) fn import_vscode_sftp(&mut self, cx: &mut Context<Self>) {
        let (mut imported, mut failed) = (0, 0);
        for (folder, _) in self.project_choices() {
            if !std::path::Path::new(&folder).join(".vscode").join("sftp.json").is_file() {
                continue;
            }
            match office::import_from_vscode(&folder) {
                Ok(_) => imported += 1,
                Err(_) => failed += 1,
            }
        }
        let message = if imported + failed == 0 { "No project has .vscode/sftp.json".to_string() } else { format!("Imported {imported} projects from VS Code SFTP ({failed} failed)") };
        self.hub.read().notice.replace(message);
        cx.notify();
    }

    pub(crate) fn open_connector_sheet(&mut self, connector: Connector, window: &mut Window, cx: &mut Context<Self>) {
        self.connector_form.fill(&connector, window, cx);
        let view = cx.entity();
        window.open_sheet(cx, move |sheet, _, cx| fill_connector_sheet(sheet, &view, cx));
    }

    pub(super) fn test_connector(&mut self, cx: &mut Context<Self>) {
        let connector = self.connector_form.read(cx);
        let typed_password = self.connector_form.password.read(cx).value().to_string();
        if !typed_password.is_empty() && !connector.id.is_empty() {
            if let Err(error) = office::secrets::save(&office::secrets::connector_password_name(&connector.id), &typed_password) {
                self.connector_form.result = Some((false, format!("Could not save the password: {error}")));
                cx.notify();
                return;
            }
            self.connector_form.password_saved = true;
        }
        if connector.id.is_empty() && !typed_password.is_empty() {
            self.connector_form.result = Some((false, "Save first, then test (the password is stored with the saved server).".into()));
            cx.notify();
            return;
        }
        let connection = Connection::for_connector(&connector);
        let key = (!connector.id.is_empty()).then(|| test_key(&connector.id));
        self.connector_form.busy = true;
        self.connector_form.result = Some((true, "Connecting…".into()));
        cx.notify();
        let work = cx.background_executor().spawn(async move { office::remote::test_connection(&connection) });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |this, cx| {
                this.connector_form.busy = false;
                let result = match outcome {
                    Ok(message) => (true, message),
                    Err(error) => (false, format!("{error:#}")),
                };
                if let Some(key) = &key {
                    remember_test(key, result.0, &result.1);
                }
                this.connector_form.result = Some(result);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn save_connector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let connector = self.connector_form.read(cx);
        self.connector_form.result = Some(match office::connection::save_connector(&connector) {
            Ok(id) => {
                self.connector_form.editing = Some(id.clone());
                match self.connector_form.save_typed_password(&id, window, cx) {
                    Ok(()) => (true, "Saved.".into()),
                    Err(error) => (false, format!("Saved, but the password was not: {error}")),
                }
            }
            Err(error) => (false, format!("Could not save: {error}")),
        });
        cx.notify();
    }

    pub(super) fn delete_connector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.connector_form.editing.clone() else { return };
        match office::connection::remove_connector(&id) {
            Ok(()) => {
                settings_list::forget_test(&test_key(&id));
                window.close_sheet(cx)
            }
            Err(error) => self.connector_form.result = Some((false, error.to_string())),
        }
        cx.notify();
    }
}
