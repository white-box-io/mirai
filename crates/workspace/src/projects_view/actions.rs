use super::*;

impl MiraiWindow {
    /// The project list, rebuilt only when the hub changed since the last build.
    pub(super) fn project_rows(&mut self) -> std::rc::Rc<Vec<ProjectRow>> {
        if let Some((changes, rows)) = &self.project_filters.rows_cache
            && *changes == self.hub_changes
        {
            return rows.clone();
        }
        let list = self.hub.read().project_list();
        let rows: Vec<ProjectRow> = list.get("projects").and_then(Value::as_array).map(|projects| projects.iter().map(ProjectRow::from_json).collect()).unwrap_or_default();
        let rows = std::rc::Rc::new(rows);
        self.project_filters.rows_cache = Some((self.hub_changes, rows.clone()));
        rows
    }

    pub(super) fn choose_project_page(&mut self, folder: String, cx: &mut Context<Self>) {
        self.project_filters.chosen = Some(folder);
        cx.notify();
    }

    /// Reads the chosen project's page data in the background; the old data stays on screen until the new arrives.
    pub(crate) fn reload_project_page(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.project_filters.chosen.clone().or_else(|| self.project_filters.data.as_ref().map(|data| data.folder.clone())) else { return };
        self.start_project_page_load(folder, cx);
    }

    pub(super) fn start_project_page_load(&mut self, folder: String, cx: &mut Context<Self>) {
        self.project_filters.loading_folder = Some(folder.clone());
        let work = {
            let folder = folder.clone();
            cx.background_executor().spawn(async move { PageData::load(&folder) })
        };
        cx.spawn(async move |this, cx| {
            let data = work.await;
            let _ = this.update(cx, |this, cx| this.apply_loaded_project_page(data, cx));
        })
        .detach();
    }

    fn apply_loaded_project_page(&mut self, data: PageData, cx: &mut Context<Self>) {
        let filters = &mut self.project_filters;
        if filters.loading_folder.as_deref() == Some(data.folder.as_str()) {
            filters.loading_folder = None;
        }
        if filters.shown_folder != data.folder {
            filters.shown_folder = data.folder.clone();
            filters.server_test = None;
        }
        filters.links = data.all_links.clone();
        filters.inputs_stale = true;
        let connection_id = data.link.as_ref().map(|link| link.mysql_connection.clone()).filter(|id| !id.is_empty());
        filters.data = Some(data);
        if let Some(connection_id) = connection_id {
            self.load_project_databases(connection_id, cx);
        }
        cx.notify();
    }

    /// Saves the link and updates the page data in place, so a toggle does not reload the page.
    pub(super) fn save_project_link(&mut self, link: ProjectLink, cx: &mut Context<Self>) {
        if let Err(error) = office::connection::save_link(&link) {
            self.hub.read_notice(format!("Could not save the server link: {error:#}"));
            self.reload_project_page(cx);
            return;
        }
        let filters = &mut self.project_filters;
        match filters.links.iter_mut().find(|existing| agent::projects::same_folder(&existing.local_root, &link.local_root)) {
            Some(existing) => *existing = link.clone(),
            None => filters.links.push(link.clone()),
        }
        if let Some(data) = filters.data.as_mut() {
            data.link = Some(link);
        }
        filters.inputs_stale = true;
        cx.notify();
    }

    pub(super) fn unlink_project_server(&mut self, folder: String, cx: &mut Context<Self>) {
        if let Err(error) = office::connection::remove_link(&folder) {
            self.hub.read_notice(format!("Could not unlink: {error:#}"));
            self.reload_project_page(cx);
            return;
        }
        let filters = &mut self.project_filters;
        filters.links.retain(|existing| !agent::projects::same_folder(&existing.local_root, &folder));
        if let Some(data) = filters.data.as_mut().filter(|data| data.folder == folder) {
            data.link = None;
        }
        filters.inputs_stale = true;
        cx.notify();
    }

    pub(super) fn import_project_server(&mut self, folder: String, cx: &mut Context<Self>) {
        if let Err(error) = office::import_from_vscode(&folder) {
            self.hub.read_notice(format!("Import failed: {error:#}"));
        }
        self.reload_project_page(cx);
    }

    pub(super) fn test_project_server(&mut self, link: ProjectLink, cx: &mut Context<Self>) {
        let connector = office::connection::connectors().into_iter().find(|connector| connector.id == link.connector_id);
        let connection = Connection::from_parts(&link, connector.as_ref());
        let folder = link.local_root.clone();
        self.project_filters.server_test = Some((true, "Connecting…".into()));
        cx.notify();
        let work = cx.background_executor().spawn(async move { office::remote::test_connection(&connection) });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |this, cx| {
                this.project_filters.test_results.insert(folder, outcome.is_ok());
                this.project_filters.server_test = Some(match outcome {
                    Ok(message) => (true, message),
                    Err(error) => (false, format!("{error:#}")),
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// Lists the databases on a MySQL connection in the background, once per connection.
    pub(super) fn load_project_databases(&mut self, connection_id: String, cx: &mut Context<Self>) {
        if self.project_filters.databases.as_ref().is_some_and(|(id, _)| *id == connection_id) {
            return;
        }
        self.project_filters.databases = Some((connection_id.clone(), Ok(Vec::new())));
        let lookup_id = connection_id.clone();
        let work = cx.background_executor().spawn(async move {
            let connection = office::mysql::load().into_iter().find(|connection| connection.id == lookup_id).ok_or_else(|| "connection not found".to_string())?;
            office::mysql::databases(&connection).map_err(|error| format!("{error:#}"))
        });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.project_filters.databases.as_ref().is_some_and(|(id, _)| *id == connection_id) {
                    this.project_filters.databases = Some((connection_id, outcome));
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
