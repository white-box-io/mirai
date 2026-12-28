use crate::database::prelude::*;

/// Estimated rows per table, from information_schema. Empty when the server refuses.
fn table_row_counts(connection: &MysqlConnection, database: &str) -> std::collections::HashMap<String, String> {
    let database_literal = office::mysql::sql_string_literal(database);
    let sql = format!("SELECT TABLE_NAME, TABLE_ROWS FROM TABLES WHERE TABLE_SCHEMA = {database_literal} LIMIT 100000");
    let outcome = office::mysql::with_source("Database page", || office::mysql::run(connection, "information_schema", &sql));
    let Ok(grid) = outcome else { return Default::default() };
    grid.rows.into_iter().filter_map(|row| Some((row.first()?.clone(), row.get(1)?.clone()))).collect()
}

impl MiraiWindow {
    /// Runs blocking MySQL work off the UI thread, then hands the result back.
    pub(crate) fn run_mysql<T: Send + 'static>(&mut self, work: impl FnOnce() -> anyhow::Result<T> + Send + 'static, done: impl FnOnce(&mut Self, anyhow::Result<T>) + 'static, cx: &mut Context<Self>) {
        self.mysql.tool_busy = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                this.mysql.tool_busy = false;
                done(this, outcome);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn load_databases(&mut self, other: bool, cx: &mut Context<Self>) {
        let side = if other { &self.mysql.other } else { &self.mysql.main };
        let Some(connection) = connection_by_id(&side.connection) else { return };
        let requested_connection = side.connection.clone();
        if other { &mut self.mysql.other } else { &mut self.mysql.main }.loading_databases = true;
        self.run_mysql(
            move || office::mysql::databases(&connection),
            move |this, outcome| {
                let side = if other { &mut this.mysql.other } else { &mut this.mysql.main };
                if side.connection != requested_connection {
                    return;
                }
                side.loading_databases = false;
                side.picker_synced = false;
                match outcome {
                    Ok(databases) => side.databases = databases,
                    Err(error) => this.mysql.tool_output = format!("Could not list databases: {error:#}"),
                }
            },
            cx,
        );
    }

    pub(crate) fn load_tables(&mut self, other: bool, cx: &mut Context<Self>) {
        let side = if other { &self.mysql.other } else { &self.mysql.main };
        let Some(connection) = connection_by_id(&side.connection) else { return };
        let database = side.database.clone();
        if database.is_empty() {
            return;
        }
        let requested_connection = side.connection.clone();
        let requested_database = database.clone();
        if other { &mut self.mysql.other } else { &mut self.mysql.main }.loading_tables = true;
        self.run_mysql(
            move || Ok((office::mysql::tables(&connection, &database)?, table_row_counts(&connection, &database))),
            move |this, outcome| {
                let side = if other { &mut this.mysql.other } else { &mut this.mysql.main };
                if side.connection != requested_connection || side.database != requested_database {
                    return;
                }
                side.loading_tables = false;
                side.table_picker_synced = false;
                match outcome {
                    Ok((tables, row_counts)) => {
                        side.tables = tables;
                        side.table_rows = row_counts;
                    }
                    Err(error) => this.mysql.tool_output = format!("Could not list tables: {error:#}"),
                }
            },
            cx,
        );
    }

    pub(crate) fn pick_connection(&mut self, other: bool, id: String, cx: &mut Context<Self>) {
        let default_database = connection_by_id(&Some(id.clone())).map(|connection| connection.default_database).unwrap_or_default();
        let side = if other { &mut self.mysql.other } else { &mut self.mysql.main };
        *side = DatabaseSide { connection: Some(id), database: default_database.clone(), ..DatabaseSide::default() };
        self.mysql.tool_output.clear();
        if !other {
            self.mysql.table = None;
            self.mysql.columns.clear();
            self.mysql.indexes.clear();
            self.mysql.foreign_keys.clear();
        }
        self.load_databases(other, cx);
        if !default_database.is_empty() {
            self.load_tables(other, cx);
        }
    }

    pub(crate) fn pick_database(&mut self, other: bool, database: String, cx: &mut Context<Self>) {
        let side = if other { &mut self.mysql.other } else { &mut self.mysql.main };
        side.database = database;
        side.tables.clear();
        side.table_picker_synced = false;
        self.mysql.tool_output.clear();
        if !other {
            self.mysql.table = None;
            self.mysql.picked.clear();
        }
        self.load_tables(other, cx);
    }

    pub(crate) fn open_table(&mut self, table: String, cx: &mut Context<Self>) {
        let Some(connection) = connection_by_id(&self.mysql.main.connection) else { return };
        let database = self.mysql.main.database.clone();
        self.mysql.table = Some(table.clone());
        self.run_mysql(
            move || Ok((office::mysql::columns(&connection, &database, &table)?, office::mysql::indexes(&connection, &database, &table)?, office::db_foreign_keys::foreign_keys(&connection, &database, &table)?)),
            |this, outcome| match outcome {
                Ok((columns, indexes, foreign_keys)) => {
                    this.mysql.columns = columns;
                    this.mysql.indexes = indexes;
                    this.mysql.foreign_keys = foreign_keys;
                }
                Err(error) => this.mysql.tool_output = format!("Could not read the table: {error:#}"),
            },
            cx,
        );
    }

    pub(crate) fn render_side_pickers(&self, other: bool, label: &str, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let side = if other { &self.mysql.other } else { &self.mysql.main };
        let connection_pick: fn(&mut MiraiWindow, String, &mut Context<MiraiWindow>) = if other { |this, id, cx| this.pick_connection(true, id, cx) } else { |this, id, cx| this.pick_connection(false, id, cx) };
        let database_picker = if other { &self.mysql.other_database_picker } else { &self.mysql.main_database_picker };
        let muted = ::theme::palette(cx).text_muted;
        let suffix = if other { "b" } else { "a" };
        let database_part = if side.loading_databases {
            h_flex().gap_2().items_center().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(ui::spinner(muted)).child("Loading databases…").into_any_element()
        } else if side.connection.is_some() {
            div().w(px(260.)).child(Select::new(database_picker).small().placeholder("Pick a database").search_placeholder("Search databases")).into_any_element()
        } else {
            div().into_any_element()
        };
        h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(56.)).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(label.to_string()))
            .child(picker(SharedString::from(format!("db-connection-{suffix}")), connection_name(&side.connection), connection_options(), connection_pick, view))
            .child(database_part)
    }

    /// Puts freshly loaded database lists into the searchable pickers (needs the window).
    pub(crate) fn sync_database_pickers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for other in [false, true] {
            let side = if other { &mut self.mysql.other } else { &mut self.mysql.main };
            if side.picker_synced {
                continue;
            }
            side.picker_synced = true;
            let (databases, database) = (side.databases.clone(), side.database.clone());
            let picker = if other { self.mysql.other_database_picker.clone() } else { self.mysql.main_database_picker.clone() };
            picker.update(cx, |picker, cx| {
                picker.set_items(SearchableVec::new(databases), window, cx);
                if database.is_empty() {
                    picker.set_selected_index(None, window, cx);
                } else {
                    picker.set_selected_value(&database, window, cx);
                }
            });
        }
    }
}
