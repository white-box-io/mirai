use crate::database::prelude::*;
use office::mysql::PagedGrid;

pub(crate) const GRID_ROWS_SHOWN: usize = 500;
pub(crate) const GRID_COLUMN_WIDTH: Pixels = px(168.);
pub(crate) const GRID_INDEX_WIDTH: Pixels = px(84.);
pub(crate) const GRID_HEIGHT: f32 = 460.;
pub(crate) const GRID_ROW_HEIGHT: f32 = 28.;
pub(crate) const PAGE_SIZES: [usize; 4] = [50, 100, 200, 500];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultTab {
    Results,
    Structure,
    Indexes,
    ForeignKeys,
    Messages,
}

impl ResultTab {
    pub(crate) const ALL: [ResultTab; 5] = [ResultTab::Results, ResultTab::Structure, ResultTab::Indexes, ResultTab::ForeignKeys, ResultTab::Messages];

    pub(crate) fn label(self) -> &'static str {
        match self {
            ResultTab::Results => "Results",
            ResultTab::Structure => "Structure",
            ResultTab::Indexes => "Indexes",
            ResultTab::ForeignKeys => "Foreign keys",
            ResultTab::Messages => "Messages",
        }
    }
}

/// Which rows an export takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportScope {
    Selected,
    Page,
    AllRows,
}

/// The Query tab's result: one page of rows, the SQL that made it, and what the user ticked.
pub(crate) struct QueryResult {
    pub(crate) grid: std::rc::Rc<Grid>,
    pub(crate) sql: String,
    /// 0-based page.
    pub(crate) page: usize,
    pub(crate) page_size: usize,
    pub(crate) total: Option<u64>,
    pub(crate) filter: String,
    pub(crate) shown: std::rc::Rc<Vec<usize>>,
    /// Ticked rows (indexes into `grid.rows`).
    pub(crate) selected: std::rc::Rc<BTreeSet<usize>>,
    /// "Select all <total>": every row on the server is chosen.
    pub(crate) all_selected: bool,
    /// Indexes of the columns the grid shows, in order.
    pub(crate) visible: Vec<usize>,
    pub(crate) tab: ResultTab,
}

/// Positions of `names` among `columns`; names the result lacks are skipped. Empty means every column.
pub(crate) fn visible_from_names(columns: &[String], names: &[String]) -> Vec<usize> {
    let found: Vec<usize> = names.iter().filter_map(|name| columns.iter().position(|column| column == name)).collect();
    if found.is_empty() { (0..columns.len()).collect() } else { found }
}

impl QueryResult {
    pub(crate) fn new(paged: PagedGrid, sql: String, saved_columns: Option<&Vec<String>>) -> Self {
        let visible = match saved_columns {
            Some(names) => visible_from_names(&paged.grid.columns, names),
            None => (0..paged.grid.columns.len()).collect(),
        };
        let shown = (0..paged.grid.rows.len()).collect();
        Self {
            grid: std::rc::Rc::new(paged.grid),
            sql,
            page: paged.page,
            page_size: paged.page_size,
            total: paged.total,
            filter: String::new(),
            shown: std::rc::Rc::new(shown),
            selected: Default::default(),
            all_selected: false,
            visible,
            tab: ResultTab::Results,
        }
    }

    pub(crate) fn total_pages(&self) -> Option<usize> {
        self.total.map(|total| (total as usize).div_ceil(self.page_size.max(1)).max(1))
    }

    pub(crate) fn row_number(&self, index: usize) -> usize {
        self.page * self.page_size + index + 1
    }

    pub(crate) fn all_shown_selected(&self) -> bool {
        !self.shown.is_empty() && self.shown.iter().all(|index| self.selected.contains(index))
    }

    pub(crate) fn selected_on_page(&self) -> usize {
        self.shown.iter().filter(|index| self.selected.contains(index)).count()
    }

    pub(crate) fn selected_count(&self) -> usize {
        if self.all_selected { self.total.unwrap_or(0) as usize } else { self.selected_on_page() }
    }

    pub(crate) fn toggle_row(&mut self, index: usize) {
        self.all_selected = false;
        let selected = std::rc::Rc::make_mut(&mut self.selected);
        if !selected.remove(&index) {
            selected.insert(index);
        }
    }

    pub(crate) fn toggle_all_shown(&mut self) {
        self.all_selected = false;
        let select = !self.all_shown_selected();
        let shown = self.shown.clone();
        let selected = std::rc::Rc::make_mut(&mut self.selected);
        for index in shown.iter() {
            if select {
                selected.insert(*index);
            } else {
                selected.remove(index);
            }
        }
    }

    pub(crate) fn select_everything(&mut self) {
        self.all_selected = true;
        self.selected = std::rc::Rc::new(self.shown.iter().copied().collect());
    }

    pub(crate) fn clear_selection(&mut self) {
        self.all_selected = false;
        self.selected = Default::default();
    }

    pub(crate) fn visible_names(&self) -> Vec<String> {
        self.visible.iter().filter_map(|position| self.grid.columns.get(*position).cloned()).collect()
    }

    fn visible_cells(&self, row: &[String]) -> Vec<String> {
        self.visible.iter().filter_map(|position| row.get(*position).cloned()).collect()
    }

    /// Shown columns and the rows of this page: the ticked ones, or the whole page.
    pub(crate) fn export_data(&self, scope: ExportScope) -> (Vec<String>, Vec<Vec<String>>) {
        let wanted = |index: &&usize| scope != ExportScope::Selected || self.selected.contains(index);
        let rows = self.shown.iter().filter(wanted).filter_map(|index| self.grid.rows.get(*index)).map(|row| self.visible_cells(row)).collect();
        (self.visible_names(), rows)
    }

    /// Re-filters only when the search text changed, so a redraw costs nothing.
    pub(crate) fn apply_filter(&mut self, filter: &str) {
        let filter = filter.trim().to_lowercase();
        if filter == self.filter {
            return;
        }
        let shown = self.grid.rows.iter().enumerate().filter(|(_, row)| filter.is_empty() || row.iter().any(|value| value.to_lowercase().contains(&filter))).map(|(index, _)| index).collect();
        self.shown = std::rc::Rc::new(shown);
        self.filter = filter;
    }
}

pub(crate) fn grid_cell(text: String) -> Div {
    div().w(GRID_COLUMN_WIDTH).flex_none().px_2().truncate().child(text)
}

const PREVIEW_ROW_HEIGHT: f32 = 26.;
const PREVIEW_MAX_HEIGHT: f32 = 440.;

fn preview_cell(text: String, header: bool) -> Div {
    div().w(GRID_COLUMN_WIDTH).flex_none().px_2().truncate().when(header, |cell| cell.font_weight(FontWeight::MEDIUM)).child(text)
}

fn preview_row(grid: &Grid, position: usize, stripe: Hsla) -> Option<AnyElement> {
    let row = grid.rows.get(position)?;
    let line = h_flex().h(px(PREVIEW_ROW_HEIGHT)).items_center().when(position % 2 == 1, |line| line.bg(stripe));
    Some(line.children(row.iter().map(|value| preview_cell(value.clone(), false))).into_any_element())
}

/// Only the rows on screen are built. The header and rows share one wide box that scrolls sideways.
pub(crate) fn render_grid(grid: std::sync::Arc<Grid>, cx: &App) -> impl IntoElement + use<> {
    let palette = ::theme::palette(cx);
    let shown =grid.rows.len().min(GRID_ROWS_SHOWN);
    let width = GRID_COLUMN_WIDTH * grid.columns.len().max(1) as f32;
    let header = h_flex().w(width).h(px(28.)).items_center().bg(palette.raised).border_b_1().border_color(palette.line).children(grid.columns.iter().map(|column| preview_cell(column.clone(), true)));
    let stripe = palette.recess.opacity(0.5);
    let rows_height = (shown as f32 * PREVIEW_ROW_HEIGHT).min(PREVIEW_MAX_HEIGHT);
    let rows_grid = grid.clone();
    let rows = uniform_list("db-grid-rows", shown, move |range, _, _| range.filter_map(|position| preview_row(&rows_grid, position, stripe)).collect::<Vec<_>>()).w(width).h(px(rows_height));
    let summary = if grid.rows.len() > shown { format!("{} rows · showing {shown} · {} ms", grid.rows.len(), grid.millis) } else { format!("{} rows · {} ms", grid.rows.len(), grid.millis) };
    v_flex()
        .gap_1()
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(summary))
        .child(
            div()
                .id("db-grid")
                .overflow_x_scroll()
                .rounded(ui::kit::tokens::radius_xl())
                .border_1()
                .border_color(palette.line)
                .font_family(::theme::CODE_FONT)
                .text_size(ui::kit::tokens::text_ui_sm(cx))
                .child(v_flex().w(width).child(header).child(rows)),
        )
}
