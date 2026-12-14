use super::card::card_note;
use crate::database::prelude::*;
use crate::database::table_menu::table_menu;

const TABLE_LIST_MAX_HEIGHT: Pixels = px(360.);

/// 1234567 becomes "1,234,567"; text that is not a number (views report NULL) becomes "".
pub(crate) fn row_count_label(raw: &str) -> String {
    let Ok(count) = raw.trim().parse::<u64>() else { return String::new() };
    let digits = count.to_string();
    let mut label = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position) % 3 == 0 {
            label.push(',');
        }
        label.push(digit);
    }
    label
}

impl MiraiWindow {
    /// Tables of the picked database: search, row counts, click to open, right-click for the table menu.
    pub(crate) fn render_tables_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let query = self.mysql.table_search.read(cx).value().trim().to_lowercase();
        let side = &self.mysql.main;
        let names: Vec<String> = side.tables.iter().filter(|name| query.is_empty() || name.to_lowercase().contains(&query)).cloned().collect();
        let total = side.tables.len();
        let (loading, has_connection) = (side.loading_tables, side.connection.is_some());
        let mut list = v_flex().id("db-tables-list").max_h(TABLE_LIST_MAX_HEIGHT).overflow_y_scrollbar().p_1();
        if loading {
            list = list.child(h_flex().p_2().gap_2().items_center().text_xs().text_color(theme.muted_foreground).child(ui::spinner(theme.muted_foreground)).child("Loading tables…"));
        } else if !has_connection {
            list = list.child(card_note("Pick a connection and a database.", cx));
        } else if total == 0 {
            list = list.child(card_note("No tables in this database.", cx)).child(
                div().px_2().pb_2().child(Button::new("db-tables-retry").outline().icon(ui::mirai_icon("refresh")).label("Retry").on_click(cx.listener(|this, _, _, cx| this.load_tables(false, cx)))),
            );
        } else if names.is_empty() {
            list = list.child(card_note("No table matches.", cx));
        }
        for name in &names {
            list = list.child(self.render_table_row(name, cx));
        }
        v_flex()
            .child(div().p_1().child(Input::new(&self.mysql.table_search).cleanable(true)))
            .child(div().px_2().pb_1().text_xs().text_color(theme.muted_foreground).child(format!("{} of {total} tables", names.len())))
            .child(list)
    }

    /// One table line, shared by the Tables and Pinned cards.
    pub(crate) fn render_table_row(&self, name: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let view = cx.entity();
        let selected = self.mysql.table.as_deref() == Some(name);
        let pinned = self.is_pinned(name);
        let count = self.mysql.main.table_rows.get(name).map(|raw| row_count_label(raw)).unwrap_or_default();
        let templates = self.mysql.page.templates.clone();
        let (click_name, menu_name) = (name.to_string(), name.to_string());
        h_flex()
            .id(SharedString::from(format!("db-table-{name}")))
            .h(theme::sizes::ROW_HEIGHT)
            .px_2()
            .gap_2()
            .items_center()
            .rounded(theme.radius)
            .text_sm()
            .cursor_pointer()
            .when(selected, |row| row.bg(theme.list_active))
            .when(!selected, |row| row.hover(|style| style.bg(theme.list_hover)))
            .child(ui::mirai_icon("layout").small().text_color(theme.muted_foreground))
            .child(div().flex_1().min_w_0().truncate().child(name.to_string()))
            .child(div().text_xs().text_color(theme.muted_foreground).child(count))
            .on_click(cx.listener(move |this, _, window, cx| this.open_table_tab(click_name.clone(), window, cx)))
            .context_menu(move |menu, _, _| table_menu(menu, &view, &menu_name, pinned, &templates))
    }

    pub(crate) fn is_pinned(&self, table: &str) -> bool {
        self.mysql.page.prefs.pinned_tables.iter().any(|pinned| pinned == table)
    }

    pub(crate) fn toggle_pin(&mut self, table: &str, cx: &mut Context<Self>) {
        let pinned = &mut self.mysql.page.prefs.pinned_tables;
        match pinned.iter().position(|name| name == table) {
            Some(position) => {
                pinned.remove(position);
            }
            None => pinned.push(table.to_string()),
        }
        self.mysql.page.save_prefs();
        cx.notify();
    }
}
