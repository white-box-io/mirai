use super::*;

impl MiraiWindow {
    pub(super) fn save_mcp_port(&mut self, cx: &mut Context<Self>) {
        let typed = self.settings_inputs.mcp_port.read(cx).value().trim().to_string();
        let port = if typed.is_empty() { Some(0) } else { typed.parse::<u16>().ok().filter(|port| *port >= 1024) };
        let notice = match port {
            Some(port) => {
                let mut preferences = agent::store::load_preferences();
                preferences.mcp_port = port;
                agent::store::save_preferences(&preferences);
                "mirai-mcp port saved: restart Mirai to use it".to_string()
            }
            None => "port must be a number from 1024 to 65535".to_string(),
        };
        self.hub.read().notice.replace(notice);
        cx.notify();
    }

    pub(super) fn save_local_mysql(&mut self, cx: &mut Context<Self>) {
        let typed = self.settings_inputs.local_mysql.read(cx).value().trim().to_string();
        let mut preferences = agent::store::load_preferences();
        preferences.local_mysql = typed;
        agent::store::save_preferences(&preferences);
        let path = paths::local_mysql();
        let notice = if path.exists() { format!("local mysql.exe saved: {}", path.display()) } else { format!("saved, but {} does not exist", path.display()) };
        self.hub.read().notice.replace(notice);
        cx.notify();
    }

    pub(crate) fn export_settings(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_new_path(&paths::home_dir(), Some("mirai-settings.json"));
        let hub = self.hub.clone();
        cx.spawn(async move |_, _| {
            let Ok(Ok(Some(file))) = picked.await else { return };
            let notice = match agent::settings_bundle::export(&file) {
                Ok(()) => format!("settings exported to {}", file.display()),
                Err(error) => format!("export failed: {error:#}"),
            };
            hub.read().notice.replace(notice);
        })
        .detach();
    }

    pub(crate) fn import_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Import settings".into()) });
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = picked.await else { return };
            let Some(file) = files.first() else { return };
            let notice = match agent::settings_bundle::import(file) {
                Ok(report) => report.summary(),
                Err(error) => format!("import failed: {error:#}"),
            };
            hub.read().notice.replace(notice);
            let _ = this.update_in(cx, |_, _, cx| {
                let preferences = agent::store::load_preferences();
                theme::set_theme_names(&preferences.dark_theme_name, &preferences.light_theme_name, cx);
                let showing_dark = theme::is_dark(cx);
                theme::set_dark(showing_dark, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Imports from the editor at `index` of `agent::vscode_import::sources()`.
    pub(crate) fn import_from_editor(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = agent::vscode_import::sources().into_iter().nth(index) else { return };
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { agent::vscode_import::import(&source) }).await;
            let notice = match result {
                Ok(report) if report.settings.is_empty() && report.snippets.added == 0 => report.summary(),
                Ok(report) => format!("{}. Restart Mirai so open files use them.", report.summary()),
                Err(error) => format!("import failed: {error:#}"),
            };
            hub.read().notice.replace(notice);
            let _ = this.update_in(cx, |this, _, cx| {
                let preferences = agent::store::load_preferences();
                this.editor_pane.update(cx, |pane, _| pane.set_format_languages(preferences.format_on_save_languages.clone()));
                cx.notify();
            });
        })
        .detach();
    }
}
