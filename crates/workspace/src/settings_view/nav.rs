use super::*;

impl MiraiWindow {
    pub(super) fn render_settings_nav(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let narrow = is_narrow();
        let query = self.settings_inputs.search.read(cx).value().trim().to_lowercase();
        let back = h_flex()
            .id("settings-back")
            .h(theme::sizes::PANEL_HEADER_HEIGHT)
            .px_2()
            .gap_1()
            .items_center()
            .cursor_pointer()
            .child(Icon::new(ui::mirai_icon("chevron-down")).size(ICON_16).rotate(percentage(0.25)))
            .when(!narrow, |row| row.child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Settings")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.page = Page::Thread;
                cx.notify();
            }));
        let mut nav = v_flex()
            .w(if narrow { NAV_WIDTH_NARROW } else { NAV_WIDTH })
            .flex_none()
            .h_full()
            .p_1p5()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(back);
        if !narrow {
            nav = nav.child(div().px_1p5().pb_2().child(Input::new(&self.settings_inputs.search).prefix(Icon::new(ui::mirai_icon("search")).size(ICON_12))));
        }
        let mut list = v_flex().id("settings-nav-list").flex_1().min_h_0().overflow_y_scrollbar();
        let mut matched_any = false;
        for (group, entries) in NAV {
            let visible: Vec<&NavEntry> = entries
                .iter()
                .filter(|(tab_value, label, _)| query.is_empty() || label.to_lowercase().contains(&query) || tab_keywords(*tab_value).contains(&query))
                .collect();
            if visible.is_empty() {
                continue;
            }
            matched_any = true;
            let mut section = v_flex().gap_px().mt_3();
            if !narrow {
                section = section.child(div().px_2().py_1().text_size(px(11.)).text_color(theme.muted_foreground).child(group));
            }
            for &&(tab_value, label, icon) in &visible {
                let mut row = sidebar_row(format!("settings-tab-{label}"), SidebarRowSize::Default, tab_value == tab, window, cx)
                    .child(Icon::new(ui::mirai_icon(icon)).size(ICON_16).flex_none())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        super::pickers::refresh_icon_theme_names();
                        if tab_value == SettingsTab::Projects {
                            this.reload_project_page(cx);
                        }
                        this.open_settings(tab_value, cx)
                    }));
                row = if narrow {
                    row.justify_center().tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(window, cx))
                } else {
                    row.child(div().min_w_0().truncate().child(label))
                };
                section = section.child(row);
            }
            list = list.child(section);
        }
        if !matched_any {
            list = list.child(div().px_2().pt_1().text_size(text_ui(cx)).text_color(theme.muted_foreground).child("No matching settings."));
        }
        nav = nav.child(list);
        if !narrow {
            let version = crate::status_bar::app_version().unwrap_or_default();
            nav = nav.child(div().flex_none().px_2().py_2().text_size(px(11.)).text_color(theme.muted_foreground).child(format!("Mirai {version}")));
        }
        nav
    }

    pub(crate) fn render_settings(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tabs = self.render_settings_nav(tab, window, cx);
        let query = self.settings_inputs.search.read(cx).value().trim().to_string();
        let body = if query.is_empty() { self.render_settings_page(tab, window, cx) } else { self.render_settings_results(&query, window, cx) };
        h_flex()
            .relative()
            .size_full()
            .items_start()
            .bg(theme.background)
            .child(width_probe())
            .child(tabs)
            .child(
                div().id("settings-body").flex_1().min_w_0().h_full().overflow_y_scrollbar().child(
                    v_flex()
                        .w_full()
                        .max_w(SETTINGS_CONTENT_WIDTH_WIDE)
                        .mx_auto()
                        .px(space(if is_narrow() { 3. } else { 6. }))
                        .py(space(if is_narrow() { 5. } else { 8. }))
                        .gap(space(4.))
                        .child(body),
                ),
            )
    }

    /// Pages built from setting rows: a search shows their matching rows on one page, like VS Code.
    const SEARCHABLE_PAGES: [SettingsTab; 7] =
        [SettingsTab::Look, SettingsTab::Editor, SettingsTab::Notifications, SettingsTab::Voice, SettingsTab::Models, SettingsTab::RulesPrompts, SettingsTab::Advanced];

    /// Every setting whose title or description has all the words of the search, grouped by page.
    fn render_settings_results(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut results = v_flex().w_full().gap(space(8.));
        let mut found = false;
        for tab in Self::SEARCHABLE_PAGES {
            ui::kit::settings::search::begin(query);
            let page = self.render_settings_page(tab, window, cx);
            if ui::kit::settings::search::take_page_matches() > 0 {
                found = true;
                results = results.child(page);
            }
        }
        ui::kit::settings::search::end();
        if !found {
            return settings_empty_state("No matching settings", "Pages in the list on the left may still match by name.", cx).into_any_element();
        }
        results.into_any_element()
    }

    fn render_settings_page(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
        }
    }
}
