use crate::database::prelude::*;

/// The page keeps the active Query/Table tab's SQL box and result in `mysql.sql` and `mysql.grid`
/// (so run and export code work on them); the other tabs keep theirs inside their `OpenTab`.
impl MiraiWindow {
    pub(crate) fn take_tab_key(&mut self) -> u64 {
        let key = self.mysql.page.next_key;
        self.mysql.page.next_key += 1;
        key
    }

    fn stash_active_tab(&mut self) {
        let active = self.mysql.page.active;
        let Some(slot) = self.mysql.page.tabs.get_mut(active) else { return };
        if slot.sql.is_none() {
            return;
        }
        slot.sql = Some(self.mysql.sql.clone());
        slot.grid = self.mysql.grid.take();
    }

    fn restore_active_tab(&mut self) {
        let active = self.mysql.page.active;
        let Some(slot) = self.mysql.page.tabs.get_mut(active) else { return };
        let Some(sql) = slot.sql.clone() else { return };
        self.mysql.sql = sql;
        self.mysql.grid = slot.grid.take();
    }

    pub(crate) fn activate_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.mysql.page.tabs.len() || index == self.mysql.page.active {
            return;
        }
        self.stash_active_tab();
        self.mysql.page.active = index;
        self.restore_active_tab();
        cx.notify();
    }

    pub(crate) fn push_tab(&mut self, slot: OpenTab, cx: &mut Context<Self>) {
        self.stash_active_tab();
        self.mysql.page.tabs.push(slot);
        self.mysql.page.active = self.mysql.page.tabs.len() - 1;
        self.restore_active_tab();
        cx.notify();
    }

    /// The smallest N not used by an open "Query N" tab, so closed numbers are reused.
    fn lowest_free_query_number(&self) -> usize {
        let used: Vec<String> = self.mysql.page.tabs.iter().filter_map(|slot| match &slot.tab {
            DatabaseTab::Query { title, .. } => Some(title.clone()),
            _ => None,
        }).collect();
        (1..).find(|number| !used.contains(&format!("Query {number}"))).unwrap_or(1)
    }

    /// A new "Query N" tab with its own SQL box. `run` runs it at once.
    pub(crate) fn open_query_tab(&mut self, sql: String, run: bool, window: &mut Window, cx: &mut Context<Self>) {
        let number = self.lowest_free_query_number();
        let key = self.take_tab_key();
        let sql_state = new_sql_state(window, cx);
        sql_state.update(cx, |input, cx| input.set_value(sql, window, cx));
        self.push_tab(OpenTab { key, tab: DatabaseTab::Query { title: format!("Query {number}") }, sql: Some(sql_state), grid: None }, cx);
        if run {
            self.run_query(false, cx);
        }
    }

    /// Compare, Pull and Activity have one tab each: show it, or open it.
    pub(crate) fn open_singleton_tab(&mut self, tab: DatabaseTab, cx: &mut Context<Self>) {
        let existing = self.mysql.page.tabs.iter().position(|slot| slot.tab.same_kind(&tab));
        match existing {
            Some(index) => self.activate_tab(index, cx),
            None => {
                let key = self.take_tab_key();
                self.push_tab(OpenTab { key, tab, sql: None, grid: None }, cx);
            }
        }
    }

    pub(crate) fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let page = &mut self.mysql.page;
        if page.tabs.len() <= 1 || index >= page.tabs.len() {
            return;
        }
        page.tabs.remove(index);
        if index == page.active {
            page.active = index.min(page.tabs.len() - 1);
            self.restore_active_tab();
        } else if index < page.active {
            page.active -= 1;
        }
        cx.notify();
    }
}
