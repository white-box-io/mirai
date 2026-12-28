//! Row drawer: every column of one row as a form, with Find, a filter, prev/next and copy buttons.

use super::copy_row::{row_as_insert, row_as_json};
use crate::database::prelude::*;
use ui::kit::shell::icon_button::small_icon_button;

const ROW_FILTERS: [RowFilter; 4] = [RowFilter::All, RowFilter::WithValue, RowFilter::Empty, RowFilter::ShownInTable];

const VALUE_MAX_LINES: usize = 12;
const BREAK_EVERY: usize = 24;

struct RowField {
    position: usize,
    name: String,
    column_type: String,
    value: String,
}

fn filter_menu(menu: PopupMenu, view: &Entity<MiraiWindow>) -> PopupMenu {
    ROW_FILTERS.iter().fold(menu, |menu, filter| {
        let (view, filter) = (view.clone(), *filter);
        menu.item(PopupMenuItem::new(filter.label()).on_click(move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.mysql.page.row_filter = filter;
                cx.notify();
            })
        }))
    })
}

/// Adds a zero-width space every few characters so long words wrap.
fn breakable(value: &str) -> String {
    let mut text = String::with_capacity(value.len() + value.len() / BREAK_EVERY);
    for (count, character) in value.chars().enumerate() {
        if count > 0 && count % BREAK_EVERY == 0 {
            text.push('\u{200B}');
        }
        text.push(character);
    }
    text
}

fn is_empty_value(value: &str) -> bool {
    value.is_empty() || value == "NULL"
}

fn passes_filter(filter: RowFilter, value: &str, shown_in_table: bool) -> bool {
    match filter {
        RowFilter::All => true,
        RowFilter::WithValue => !is_empty_value(value),
        RowFilter::Empty => is_empty_value(value),
        RowFilter::ShownInTable => shown_in_table,
    }
}

impl MiraiWindow {
    pub(crate) fn open_row_drawer(&mut self, index: usize, cx: &mut Context<Self>) {
        self.mysql.page.drawer = DrawerContent::RowDetails(index);
        self.mysql.page.prefs.drawer_open = true;
        cx.notify();
    }

    fn step_row(&mut self, index: usize, forward: bool, cx: &mut Context<Self>) {
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let Some(position) = result.shown.iter().position(|shown| *shown == index) else { return };
        let target = if forward { Some(position + 1) } else { position.checked_sub(1) };
        if let Some(next) = target.and_then(|target| result.shown.get(target).copied()) {
            self.open_row_drawer(next, cx);
            return;
        }
        let page = result.page;
        let has_next_page = result.total_pages().is_some_and(|pages| page + 1 < pages) || (result.total.is_none() && result.grid.rows.len() >= result.page_size);
        if forward && has_next_page {
            self.mysql.page.row_after_load = Some(RowAfterLoad::First);
            self.load_page(page + 1, cx);
        } else if !forward && page > 0 {
            self.mysql.page.row_after_load = Some(RowAfterLoad::Last);
            self.load_page(page - 1, cx);
        }
    }

    pub(super) fn column_type_of(&self, name: &str) -> String {
        let schema_matches = self.active_table_name() == self.mysql.table;
        let column = self.mysql.columns.iter().find(|column| column.name == name);
        column.filter(|_| schema_matches).map(|column| column.column_type.clone()).unwrap_or_default()
    }

    /// Fields that pass the Find box and the filter dropdown.
    fn row_fields(&self, result: &QueryResult, row: &[String], cx: &App) -> Vec<RowField> {
        let search = self.mysql.row_search.read(cx).value().trim().to_lowercase();
        let filter = self.mysql.page.row_filter;
        result
            .grid
            .columns
            .iter()
            .enumerate()
            .filter(|(position, name)| {
                let value = row.get(*position).map(String::as_str).unwrap_or_default();
                name.to_lowercase().contains(&search) && passes_filter(filter, value, result.visible.contains(position))
            })
            .map(|(position, name)| RowField { position, name: name.clone(), column_type: self.column_type_of(name), value: row.get(position).cloned().unwrap_or_default() })
            .collect()
    }

    fn row_title(&self, result: &QueryResult, index: usize, row: &[String]) -> (String, String) {
        let total = result.total.map_or(result.grid.rows.len() as u64, |total| total);
        let table = self.active_table_name().unwrap_or_else(|| "query".into());
        let key_column = self.mysql.columns.iter().find(|column| column.key == "PRI").and_then(|column| result.grid.columns.iter().position(|name| *name == column.name)).unwrap_or(0);
        let id = row.get(key_column).cloned().unwrap_or_default();
        (format!("Row {} of {total}", result.row_number(index)), format!("{table} · {id}"))
    }

    fn render_row_header(&self, title: (String, String), index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        h_flex()
            .px_3()
            .py_2()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(v_flex().flex_1().min_w_0().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).child(title.0)).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).truncate().child(title.1)))
            .child(small_icon_button("db-row-prev", "arrow-up", cx).tooltip("Previous row").on_click(cx.listener(move |this, _, _, cx| this.step_row(index, false, cx))))
            .child(small_icon_button("db-row-next", "arrow-down", cx).tooltip("Next row").on_click(cx.listener(move |this, _, _, cx| this.step_row(index, true, cx))))
    }

    fn render_row_find(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let label = self.mysql.page.row_filter.label();
        h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().child(Input::new(&self.mysql.row_search).cleanable(true).h(px(28.))))
            .child(Button::new("db-row-filter").outline().h(px(28.)).icon(ui::mirai_icon("filter")).label(label).dropdown_caret(true).dropdown_menu(move |menu, _, _| filter_menu(menu, &view)))
    }

    fn render_row_field(field: &RowField, cx: &App) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let copied = field.value.clone();
        let value_box = div().flex_1().min_w_0().px_2().py_1().rounded(ui::kit::tokens::radius_sm()).bg(palette.field).font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).line_clamp(VALUE_MAX_LINES).whitespace_normal().child(breakable(&field.value));
        let copy_button = small_icon_button(("db-row-field-copy", field.position), "copy", cx)
            .tooltip("Copy value")
            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied.clone())));
        v_flex()
            .px_3()
            .py_1()
            .gap_1()
            .child(h_flex().gap_2().items_baseline().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).child(field.name.clone())).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(field.column_type.clone())))
            .child(h_flex().gap_1().items_center().child(value_box).child(copy_button))
    }

    fn render_row_field_list(&self, fields: Vec<RowField>, cx: &mut Context<Self>) -> AnyElement {
        if fields.is_empty() {
            return crate::drawer::state_note("search", "No column matches.", None, cx).into_any_element();
        }
        let rows = fields.iter().map(|field| Self::render_row_field(field, cx)).collect::<Vec<_>>();
        v_flex().id("db-row-fields").size_full().overflow_y_scrollbar().children(rows).into_any_element()
    }

    fn copy_row_as(&mut self, index: usize, insert: bool, cx: &mut Context<Self>) {
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let Some(row) = result.grid.rows.get(index) else { return };
        let columns = &result.grid.columns;
        let text = if insert { row_as_insert(&self.active_table_name().unwrap_or_else(|| "table".into()), columns, row) } else { row_as_json(columns, row) };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.mysql.tool_output = if insert { "Copied the INSERT statement." } else { "Copied the row as JSON." }.into();
        cx.notify();
    }

    fn render_row_actions(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let border = ::theme::palette(cx).line;
        h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .border_t_1()
            .border_color(border)
            .child(Button::new("db-row-copy-json").outline().h(px(28.)).icon(ui::mirai_icon("copy")).label("Copy JSON").on_click(cx.listener(move |this, _, _, cx| this.copy_row_as(index, false, cx))))
            .child(Button::new("db-row-copy-insert").outline().h(px(28.)).icon(ui::mirai_icon("copy")).label("Copy INSERT").on_click(cx.listener(move |this, _, _, cx| this.copy_row_as(index, true, cx))))
    }

    pub(crate) fn render_row_drawer(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let muted = ::theme::palette(cx).text_muted;
        let note = |text: &str| div().p_3().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(text.to_string()).into_any_element();
        let Some(result) = self.mysql.grid.as_ref() else { return note("Run a query to see its rows.") };
        let Some(row) = result.grid.rows.get(index) else { return note("This row is not on the current page.") };
        let fields = self.row_fields(result, row, cx);
        let title = self.row_title(result, index, row);
        let list = self.render_row_field_list(fields, cx);
        v_flex()
            .size_full()
            .child(self.render_row_header(title, index, cx))
            .child(self.render_row_find(cx))
            .child(div().flex_1().min_h_0().child(list))
            .child(self.render_row_actions(index, cx))
            .into_any_element()
    }
}
