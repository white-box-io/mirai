use crate::database::prelude::*;
use office::db_templates::DbTemplate;

/// First line of a template's SQL, for the menu rows.
pub(crate) fn first_line(sql: &str) -> String {
    sql.lines().next().unwrap_or_default().trim().to_string()
}

/// A menu row: name on the left (SQL first line under it), the key number on the right.
pub(crate) fn template_row(template: &DbTemplate, on_click: impl Fn(&mut Window, &mut App) + 'static) -> PopupMenuItem {
    let (name, preview, key) = (template.name.clone(), first_line(&template.sql), template.key);
    PopupMenuItem::element(move |_, cx| {
        let muted = ::theme::palette(cx).text_muted;
        h_flex()
            .w_full()
            .gap_3()
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).truncate().child(name.clone()))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).truncate().font_family(::theme::CODE_FONT).text_color(muted).child(preview.clone())),
            )
            .when_some(key, |row, key| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(key.to_string())))
    })
    .search_text(template.name.clone())
    .on_click(move |_, window, cx| on_click(window, cx))
}

/// The Templates ▾ menu of a query tab.
pub(crate) fn templates_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, templates: &[DbTemplate]) -> PopupMenu {
    let mut menu = ui::picker_menu(menu);
    for template in templates {
        let (view, template) = (view.clone(), template.clone());
        menu = menu.item(template_row(&template.clone(), move |window, cx| {
            let template = template.clone();
            view.update(cx, |this, cx| this.use_template(template, window, cx));
        }));
    }
    let (save_view, manage_view) = (view.clone(), view.clone());
    menu.separator()
        .item(PopupMenuItem::new("Save current query as template…").on_click(move |_, window, cx| save_view.update(cx, |this, cx| this.save_current_as_template(window, cx))))
        .item(PopupMenuItem::new("Manage templates…").on_click(move |_, window, cx| manage_view.update(cx, |this, cx| this.open_manage_templates(window, cx))))
}

impl MiraiWindow {
    pub(crate) fn reload_templates(&mut self, cx: &mut Context<Self>) {
        self.mysql.page.templates = office::db_templates::load();
        cx.notify();
    }

    /// Menu click: a new query tab with the template filled for the open table (or an empty `{table}`).
    pub(crate) fn use_template(&mut self, template: DbTemplate, window: &mut Window, cx: &mut Context<Self>) {
        let table = self.mysql.table.clone().unwrap_or_default();
        self.open_template_query(template, table, window, cx);
    }

    pub(crate) fn save_current_as_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sql = self.mysql.sql.read(cx).value().to_string();
        self.open_template_dialog(None, sql, window, cx);
    }

    /// Opens a new query tab with the template expanded. `{columns}` needs the table's column names, read in the background.
    pub(crate) fn open_template_query(&mut self, template: DbTemplate, table: String, window: &mut Window, cx: &mut Context<Self>) {
        let database = self.mysql.main.database.clone();
        let connection = connection_by_id(&self.mysql.main.connection);
        let needs_columns = template.sql.contains("{columns}") && !table.is_empty();
        let Some(connection) = connection.filter(|_| needs_columns) else {
            let sql = office::db_templates::expand(&template.sql, &table, &[], &database, "");
            self.open_query_tab(sql, false, window, cx);
            return;
        };
        let (task_database, task_table) = (database.clone(), table.clone());
        let task = cx.background_executor().spawn(async move { office::mysql::columns(&connection, &task_database, &task_table) });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let names: Vec<String> = outcome.map(|columns| columns.into_iter().map(|column| column.name).collect()).unwrap_or_default();
                let sql = office::db_templates::expand(&template.sql, &table, &names, &database, "");
                this.open_query_tab(sql, false, window, cx);
            });
        })
        .detach();
    }
}
