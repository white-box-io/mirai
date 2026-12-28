use crate::database::prelude::*;

const CELL_WIDTH: Pixels = px(160.);

fn table_row(cells: Vec<String>, header: bool, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    let row = h_flex().h(px(GRID_ROW_HEIGHT)).items_center().border_b_1().border_color(palette.line).when(header, |row| row.bg(palette.raised).font_weight(FontWeight::MEDIUM));
    cells.into_iter().fold(row, |row, cell| row.child(div().w(CELL_WIDTH).flex_none().px_2().truncate().child(cell)))
}

fn bordered_table(rows: Vec<Div>, cx: &App) -> impl IntoElement + use<> {
    let line = ::theme::palette(cx).line;
    v_flex().w_full().border_1().border_color(line).font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).children(rows)
}

fn empty_note(text: &str, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    v_flex().w_full().h(px(120.)).items_center().justify_center().border_1().border_color(palette.line).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(text.to_string())
}

impl MiraiWindow {
    /// The table the active tab shows, if it is a Table tab.
    pub(crate) fn active_table_name(&self) -> Option<String> {
        match self.mysql.page.tabs.get(self.mysql.page.active).map(|slot| &slot.tab) {
            Some(DatabaseTab::Table { name }) => Some(name.clone()),
            _ => None,
        }
    }

    fn schema_is_loaded(&self) -> bool {
        let table = self.active_table_name();
        table.is_some() && table == self.mysql.table && !self.mysql.columns.is_empty()
    }

    pub(crate) fn render_result_subtab(&self, tab: ResultTab, result: &QueryResult, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            ResultTab::Results => div().into_any_element(),
            ResultTab::Messages => self.db_render_messages(result, cx).into_any_element(),
            _ if !self.schema_is_loaded() => empty_note("Open a table from the sidebar to see its structure.", cx).into_any_element(),
            ResultTab::Structure => self.render_structure(cx).into_any_element(),
            ResultTab::Indexes => self.render_indexes(cx).into_any_element(),
            ResultTab::ForeignKeys => self.render_foreign_keys(cx),
        }
    }

    fn render_structure(&self, cx: &App) -> impl IntoElement + use<> {
        let header = table_row(["Name", "Type", "Null", "Key", "Default", "Extra"].map(String::from).to_vec(), true, cx);
        let rows = self.mysql.columns.iter().map(|column| table_row(vec![column.name.clone(), column.column_type.clone(), column.null.clone(), column.key.clone(), column.default.clone(), column.extra.clone()], false, cx));
        bordered_table(std::iter::once(header).chain(rows).collect(), cx)
    }

    fn render_indexes(&self, cx: &App) -> AnyElement {
        if self.mysql.indexes.is_empty() {
            return empty_note("This table has no indexes.", cx).into_any_element();
        }
        let header = table_row(["Name", "Unique", "Columns"].map(String::from).to_vec(), true, cx);
        let rows = self.mysql.indexes.iter().map(|index| table_row(vec![index.name.clone(), if index.unique { "yes" } else { "no" }.into(), index.columns.join(", ")], false, cx));
        bordered_table(std::iter::once(header).chain(rows).collect(), cx).into_any_element()
    }

    fn render_foreign_keys(&self, cx: &App) -> AnyElement {
        if self.mysql.foreign_keys.is_empty() {
            return empty_note("This table has no foreign keys.", cx).into_any_element();
        }
        let header = table_row(["Constraint", "Column", "References"].map(String::from).to_vec(), true, cx);
        let rows = self.mysql.foreign_keys.iter().map(|key| table_row(vec![key.name.clone(), key.column.clone(), format!("{}.{}", key.referenced_table, key.referenced_column)], false, cx));
        bordered_table(std::iter::once(header).chain(rows).collect(), cx).into_any_element()
    }

    fn db_render_messages(&self, result: &QueryResult, cx: &App) -> impl IntoElement + use<> {
        let mut lines = vec![format!("{} rows on this page · {} ms", result.grid.rows.len(), result.grid.millis)];
        if let Some(total) = result.total {
            lines.push(format!("{total} rows in total"));
        }
        lines.push(result.sql.clone());
        if !self.mysql.tool_output.is_empty() {
            lines.push(self.mysql.tool_output.clone());
        }
        let line = ::theme::palette(cx).line;
        v_flex().w_full().p_3().gap_1().border_1().border_color(line).font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).children(lines)
    }
}
