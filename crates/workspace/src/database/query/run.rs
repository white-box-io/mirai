use crate::database::prelude::*;
use office::mysql::PagedGrid;

impl MiraiWindow {
    /// Runs the active tab's SQL on the picked connection, from page 1.
    pub(crate) fn run_query(&mut self, explain: bool, cx: &mut Context<Self>) {
        let typed = self.mysql.sql.read(cx).value().trim().to_string();
        if typed.is_empty() {
            return;
        }
        let sql = if explain { format!("EXPLAIN {}", typed.trim_start_matches("EXPLAIN ").trim_start_matches("explain ")) } else { typed };
        self.start_query(sql, 0, cx);
    }

    /// SQL sent from the editor (Ctrl+Enter in a .sql file, or "Run SQL"): a new query tab on the Database page,
    /// run at once when a connection is picked.
    pub(crate) fn run_sql_from_editor(&mut self, sql: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_database(cx);
        let connected = connection_by_id(&self.mysql.main.connection).is_some();
        self.open_query_tab(sql, connected, window, cx);
        if !connected {
            self.mysql.tool_output = "Pick a connection above, then press Run.".to_string();
            cx.notify();
        }
    }

    /// Loads another page of the SQL the result was made from.
    pub(crate) fn load_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let last_page = result.total_pages().map(|pages| pages - 1);
        let page = last_page.map_or(page, |last| page.min(last));
        self.start_query(result.sql.clone(), page, cx);
    }

    pub(crate) fn set_page_size(&mut self, page_size: usize, cx: &mut Context<Self>) {
        self.mysql.page.prefs.page_size = page_size;
        self.mysql.page.save_prefs();
        match self.mysql.grid.as_ref() {
            Some(result) => self.start_query(result.sql.clone(), 0, cx),
            None => cx.notify(),
        }
    }

    fn start_query(&mut self, sql: String, page: usize, cx: &mut Context<Self>) {
        let Some(connection) = connection_by_id(&self.mysql.main.connection) else { return };
        let database = self.mysql.main.database.clone();
        let page_size = self.mysql.page.prefs.page_size.max(1);
        let Some(tab_key) = self.mysql.page.active_key() else { return };
        self.mysql.tool_output.clear();
        let stored_sql = sql.clone();
        self.run_mysql(move || office::mysql::run_page(&connection, &database, &sql, page, page_size), move |this, outcome| this.store_query_result(tab_key, stored_sql, outcome), cx);
    }

    /// The columns the user chose to remember for the table this tab shows.
    fn saved_columns_for_tab(&self, tab_key: u64) -> Option<Vec<String>> {
        let slot = self.mysql.page.tabs.iter().find(|slot| slot.key == tab_key)?;
        let DatabaseTab::Table { name } = &slot.tab else { return None };
        let connection = self.mysql.main.connection.as_deref()?;
        let key = office::db_prefs::table_key(connection, &self.mysql.main.database, name);
        self.mysql.page.prefs.table_columns.get(&key).cloned()
    }

    fn store_query_result(&mut self, tab_key: u64, sql: String, outcome: anyhow::Result<PagedGrid>) {
        let saved_columns = self.saved_columns_for_tab(tab_key);
        let result = match outcome {
            Ok(paged) => Some(QueryResult::new(paged, sql, saved_columns.as_ref())),
            Err(error) => {
                self.mysql.page.row_after_load = None;
                self.mysql.tool_output = format!("{error:#}");
                None
            }
        };
        let Some(result) = result else { return };
        if self.mysql.page.active_key() == Some(tab_key) {
            self.mysql.grid_scroll.set_offset(Point::default());
            let last_row = result.shown.len().saturating_sub(1);
            self.mysql.grid = Some(result);
            self.open_row_after_load(last_row);
        } else if let Some(slot) = self.mysql.page.tabs.iter_mut().find(|slot| slot.key == tab_key) {
            slot.grid = Some(result);
        }
    }

    fn open_row_after_load(&mut self, last_row: usize) {
        let Some(edge) = self.mysql.page.row_after_load.take() else { return };
        let row = if edge == RowAfterLoad::First { 0 } else { last_row };
        self.mysql.page.drawer = DrawerContent::RowDetails(row);
    }

    /// Opens a table's rows in a Table tab (or shows the tab it already has).
    pub(crate) fn open_table_tab(&mut self, table: String, window: &mut Window, cx: &mut Context<Self>) {
        let existing = self.mysql.page.tabs.iter().position(|slot| matches!(&slot.tab, DatabaseTab::Table { name } if *name == table));
        if let Some(index) = existing {
            self.activate_tab(index, cx);
            return;
        }
        let sql_state = new_sql_state(window, cx);
        sql_state.update(cx, |input, cx| input.set_value(format!("SELECT * FROM `{table}`"), window, cx));
        let key = self.take_tab_key();
        self.push_tab(OpenTab { key, tab: DatabaseTab::Table { name: table.clone() }, sql: Some(sql_state), grid: None }, cx);
        self.open_table(table, cx);
        self.run_query(false, cx);
    }
}
