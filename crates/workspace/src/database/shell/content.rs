use crate::database::prelude::*;

impl MiraiWindow {
    /// The body of the active tab, with a scrollbar.
    pub(crate) fn render_tab_content(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let body = match self.mysql.page.tabs.get(self.mysql.page.active).map(|slot| &slot.tab) {
            Some(DatabaseTab::Query { .. }) | None => self.render_query(cx).into_any_element(),
            Some(DatabaseTab::Table { .. }) => self.render_table_tab(cx).into_any_element(),
            Some(DatabaseTab::Compare) => self.render_compare(cx).into_any_element(),
            Some(DatabaseTab::Pull) => self.render_pull(cx).into_any_element(),
            Some(DatabaseTab::Activity) => self.render_activity(cx).into_any_element(),
        };
        let no_connections = office::mysql::load().is_empty();
        div().id("db-tab-content").flex_1().min_w_0().h_full().overflow_y_scrollbar().child(
            v_flex()
                .w_full()
                .px_4()
                .py_3()
                .gap_3()
                .when(no_connections, |page| {
                    page.child(h_flex().justify_center().child(Button::new("db-add-connection").outline().icon(ui::mirai_icon("plus")).label("Add a connection in Settings → MySQL").on_click(cx.listener(|this, _, _, cx| this.open_settings(crate::SettingsTab::Mysql, cx)))))
                })
                .child(body)
                .when(!self.mysql.tool_output.is_empty(), |page| page.child(mono_box(&self.mysql.tool_output, "db-output", cx))),
        )
    }

    /// A Table tab: its rows, shown with the same result view as a query.
    fn render_table_tab(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filter = self.mysql.result_search.read(cx).value().to_string();
        if let Some(result) = self.mysql.grid.as_mut() {
            result.apply_filter(&filter);
        }
        let waiting = self.mysql.grid.is_none() && self.mysql.tool_busy;
        v_flex()
            .gap_3()
            .when(waiting, |column| column.child(h_flex().gap_2().items_center().text_xs().text_color(cx.theme().muted_foreground).child(ui::spinner(cx.theme().muted_foreground)).child("Loading rows…")))
            .when(self.mysql.grid.is_some(), |column| column.child(self.render_result(cx)))
    }
}
