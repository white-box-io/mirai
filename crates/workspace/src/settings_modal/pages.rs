use super::*;

impl MiraiWindow {
    /// The page, or the matching rows of every page while something is typed in the search box.
    pub(super) fn render_settings_content(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.settings_inputs.text_fields.show_saved_values(window, cx);
        let query = self.settings_inputs.search.read(cx).value().trim().to_string();
        if query.is_empty() { self.render_settings_page(tab, window, cx) } else { self.render_settings_results(&query, window, cx) }
    }

    /// One page of Settings, built by the page's own renderer.
    pub(super) fn render_settings_page(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            SettingsTab::Look => self.render_look(cx).into_any_element(),
            SettingsTab::Editor => self.render_editor_page(cx).into_any_element(),
            SettingsTab::Notifications => self.render_notifications_page(cx).into_any_element(),
            SettingsTab::Voice => self.render_voice_page(window, cx).into_any_element(),
            SettingsTab::Keyboard => self.render_keyboard_page(cx).into_any_element(),
            SettingsTab::Accounts => self.render_accounts(window, cx).into_any_element(),
            SettingsTab::ApiKeys => self.render_api_keys(cx).into_any_element(),
            SettingsTab::Models => self.render_models_page(cx).into_any_element(),
            SettingsTab::RulesPrompts => self.render_rules_prompts_page(cx).into_any_element(),
            SettingsTab::Projects => self.render_projects(window, cx).into_any_element(),
            SettingsTab::Workspaces => self.render_workspaces(cx).into_any_element(),
            SettingsTab::Servers => self.render_connectors_page(cx).into_any_element(),
            SettingsTab::Databases => self.render_mysql_connections(cx).into_any_element(),
            SettingsTab::McpServers => self.render_mcp_servers(cx).into_any_element(),
            SettingsTab::LanguageServers => self.render_language_servers_page(cx).into_any_element(),
            SettingsTab::ImportExport => self.render_import_export_page(cx).into_any_element(),
            SettingsTab::Advanced => self.render_advanced(cx).into_any_element(),
            SettingsTab::Logs => self.render_logs_page(cx).into_any_element(),
            SettingsTab::Updates => self.render_updates_page(cx).into_any_element(),
        }
    }
}
