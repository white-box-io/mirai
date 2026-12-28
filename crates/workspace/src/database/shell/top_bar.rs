use crate::database::prelude::*;
use ui::kit::shell::icon_button::{icon_button, small_icon_button};

impl MiraiWindow {
    /// The first row: title, connection and database pickers, status; sidebar, drawer and refresh on the right.
    pub(crate) fn render_top_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let view = cx.entity();
        let side = &self.mysql.main;
        let connection = connection_by_id(&side.connection);
        let database_part = if side.loading_databases {
            h_flex().gap_2().items_center().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(ui::spinner(palette.text_muted)).child("Loading databases…").into_any_element()
        } else if side.connection.is_some() {
            div().w(px(220.)).child(Select::new(&self.mysql.main_database_picker).small().placeholder("Pick a database").search_placeholder("Search databases")).into_any_element()
        } else {
            div().into_any_element()
        };
        let badge = match connection.as_ref().map(|connection| &connection.kind) {
            Some(MysqlKind::Live) => div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.amber).child("Live · read-only").into_any_element(),
            Some(MysqlKind::Local) => div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.green).child("Local").into_any_element(),
            None => div().into_any_element(),
        };
        let (sidebar_open, drawer_open) = (self.mysql.page.prefs.sidebar_open, self.mysql.page.prefs.drawer_open);
        h_flex()
            .h(px(44.))
            .w_full()
            .flex_none()
            .px_4()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(div().text_size(ui::kit::tokens::text_ui_lg(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child("Database"))
            .child(picker("db-connection-a", connection_name(&side.connection), connection_options(), |this, id, cx| this.pick_connection(false, id, cx), view))
            .child(badge)
            .child(database_part)
            .child(self.render_status_text(cx))
            .child(div().flex_1())
            .child(self.top_bar_toggle("db-toggle-sidebar", "panel-left", "Show or hide the sidebar", sidebar_open, |this, cx| this.db_toggle_sidebar(cx), cx))
            .child(self.top_bar_toggle("db-toggle-drawer", "panel-right", "Show or hide the drawer", drawer_open, |this, cx| this.db_toggle_drawer(cx), cx))
            .child(small_icon_button("db-refresh", "refresh", cx).tooltip("Reload databases and tables").on_click(cx.listener(|this, _, _, cx| this.reload_database_lists(cx))))
    }

    fn top_bar_toggle(&self, id: &'static str, icon: &'static str, tooltip: &'static str, active: bool, action: fn(&mut MiraiWindow, &mut Context<MiraiWindow>), cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button(id, icon, active, cx).tooltip(tooltip).selected(active).on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
    }

    fn render_status_text(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let side = &self.mysql.main;
        let (text, color) = if self.mysql.tool_busy || side.loading_databases || side.loading_tables {
            ("Loading…".to_string(), palette.text_muted)
        } else if !self.mysql.tool_output.is_empty() && self.mysql.grid.is_none() {
            ("Error".to_string(), palette.red)
        } else if side.connection.is_none() {
            ("No connection picked".to_string(), palette.text_muted)
        } else if let Some(result) = self.mysql.grid.as_ref() {
            (format!("Connected · {} ms", result.grid.millis), palette.text_muted)
        } else {
            ("Connected".to_string(), palette.text_muted)
        };
        div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(color).child(text)
    }

    pub(crate) fn db_toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.mysql.page.prefs.sidebar_open = !self.mysql.page.prefs.sidebar_open;
        self.mysql.page.save_prefs();
        cx.notify();
    }

    pub(crate) fn db_toggle_drawer(&mut self, cx: &mut Context<Self>) {
        self.mysql.page.prefs.drawer_open = !self.mysql.page.prefs.drawer_open;
        self.mysql.page.save_prefs();
        cx.notify();
    }

    /// Reloads the database list and the table list of the picked connection.
    pub(crate) fn reload_database_lists(&mut self, cx: &mut Context<Self>) {
        self.load_databases(false, cx);
        self.load_tables(false, cx);
    }
}
