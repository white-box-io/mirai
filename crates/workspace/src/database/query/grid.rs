use crate::database::prelude::*;
use gpui_kit::component::checkbox::Checkbox;
use ui::kit::shell::icon_button::small_icon_button;

const MAX_GRID_VIEW_WIDTH: f32 = 3000.;

/// The range of visible-column positions on screen at this horizontal scroll, with one spare each side.
fn column_window(result: &QueryResult, scroll_x: Pixels) -> std::ops::Range<usize> {
    let column_width = GRID_COLUMN_WIDTH.as_f32();
    let first = ((-scroll_x.as_f32()) / column_width).floor().max(0.) as usize;
    let first = first.saturating_sub(1).min(result.visible.len());
    let last = (first + (MAX_GRID_VIEW_WIDTH / column_width) as usize + 2).min(result.visible.len());
    first..last
}

fn column_spacer(count: usize) -> Div {
    div().w(GRID_COLUMN_WIDTH * count as f32).flex_none()
}

impl MiraiWindow {
    fn grid_header(&self, result: &QueryResult, width: Pixels, columns: std::ops::Range<usize>, cx: &mut Context<Self>) -> Div {
        let palette = ::theme::palette(cx);
        let all_box = Checkbox::new("db-grid-all").checked(result.all_shown_selected()).indeterminate(!result.all_shown_selected() && result.selected_on_page() > 0).on_click(cx.listener(|this, _, _, cx| {
            if let Some(result) = this.mysql.grid.as_mut() {
                result.toggle_all_shown();
            }
            cx.notify();
        }));
        let mut header = h_flex().w(width).h(px(28.)).items_center().bg(palette.raised).border_b_1().border_color(palette.line).child(div().w(GRID_INDEX_WIDTH).flex_none().px_2().child(all_box));
        header = header.child(column_spacer(columns.start));
        for name in result.visible_names().into_iter().skip(columns.start).take(columns.len()) {
            header = header.child(div().w(GRID_COLUMN_WIDTH).flex_none().px_2().truncate().font_weight(FontWeight::MEDIUM).text_color(palette.text_soft).child(name));
        }
        header
    }

    /// The row number; on hover, or while ticked or open, an "open row details" button takes its place.
    fn row_number_cell(&self, result: &QueryResult, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let group =SharedString::from(format!("db-row-{index}"));
        let pinned = result.selected.contains(&index) || self.mysql.page.drawer == DrawerContent::RowDetails(index);
        let number = div().absolute().inset_0().flex().items_center().justify_center().text_color(palette.text_muted).child(result.row_number(index).to_string());
        let number = if pinned { number.opacity(0.) } else { number.group_hover(group.clone(), |style| style.opacity(0.)) };
        let open = small_icon_button(("db-row-open", index), "expand", cx).tooltip("Open row details").on_click(cx.listener(move |this, _, _, cx| this.open_row_drawer(index, cx)));
        let open = div().absolute().inset_0().opacity(if pinned { 1. } else { 0. }).group_hover(group.clone(), |style| style.opacity(1.)).child(open);
        div().group(group).relative().size(px(28.)).flex_none().child(number).child(open)
    }

    fn grid_row(&self, result: &QueryResult, position: usize, width: Pixels, columns: std::ops::Range<usize>, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let palette = ::theme::palette(cx);
        let index =*result.shown.get(position)?;
        let row = result.grid.rows.get(index)?;
        let tick_checked = result.selected.contains(&index);
        let tick = Checkbox::new(SharedString::from(format!("db-grid-row-{index}"))).checked(tick_checked).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(result) = this.mysql.grid.as_mut() {
                result.toggle_row(index);
            }
            cx.notify();
        }));
        let mut line = h_flex()
            .w(width)
            .h(px(GRID_ROW_HEIGHT))
            .items_center()
            .when(position % 2 == 1, |line| line.bg(palette.recess.opacity(0.5)))
            .when(tick_checked, |line| line.bg(palette.accent.opacity(0.10)))
            .hover({
                let hover = palette.hover;
                move |line| line.bg(hover)
            })
            .child(h_flex().w(GRID_INDEX_WIDTH).flex_none().px_2().gap_1().items_center().child(tick).child(self.row_number_cell(result, index, cx)));
        line = line.child(column_spacer(columns.start));
        for column in &result.visible[columns] {
            line = line.child(grid_cell(row.get(*column).cloned().unwrap_or_default()));
        }
        Some(line)
    }

    /// A virtual grid: only the visible rows are drawn. Scrolls both ways, so 250+ columns fit.
    pub(crate) fn render_result_grid(&self, result: &QueryResult, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let width =GRID_COLUMN_WIDTH * result.visible.len().max(1) as f32 + GRID_INDEX_WIDTH;
        let offset = self.mysql.grid_scroll.offset();
        let first = ((-offset.y.as_f32()) / GRID_ROW_HEIGHT).floor().max(0.) as usize;
        let last = (first + (GRID_HEIGHT / GRID_ROW_HEIGHT) as usize + 4).min(result.shown.len());
        let columns = column_window(result, offset.x);
        let mut window_rows = v_flex().absolute().top(px(first as f32 * GRID_ROW_HEIGHT)).left_0().w(width);
        for position in first.min(last)..last {
            window_rows = window_rows.children(self.grid_row(result, position, width, columns.clone(), cx));
        }
        let body_height = (result.shown.len() as f32 * GRID_ROW_HEIGHT).max(GRID_ROW_HEIGHT);
        let body = div().id("db-grid-body").h(px(GRID_HEIGHT.min(body_height + 2.))).overflow_scroll().track_scroll(&self.mysql.grid_scroll).child(div().relative().w(width).h(px(body_height)).child(window_rows));
        v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(ui::kit::tokens::radius_lg())
            .border_1()
            .border_color(palette.line)
            .font_family(::theme::CODE_FONT)
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .child(div().w_full().overflow_hidden().child(self.grid_header(result, width, columns, cx).ml(offset.x)))
            .child(div().relative().w_full().child(body).vertical_scrollbar(&self.mysql.grid_scroll).horizontal_scrollbar(&self.mysql.grid_scroll))
    }
}
