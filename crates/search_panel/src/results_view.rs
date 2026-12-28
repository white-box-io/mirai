//! The result list: one header row per file, then its matching lines.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use std::ops::Range;

use crate::folder_search::FileMatches;
use crate::{SearchPanel, SearchPanelEvent};

const LINE_NUMBER_WIDTH: Pixels = px(36.);
const FILE_ROW_HEIGHT: Pixels = px(28.);
const LINE_ROW_HEIGHT: Pixels = px(26.);
const LIST_INSET: Pixels = px(6.);

pub(crate) fn note_column() -> Div {
    v_flex().w_full().flex_1().items_center().justify_center().gap(px(8.)).px(px(24.)).py(px(24.))
}

/// The empty and error states: an icon, one line and, when there is something to do, its button.
pub(crate) fn state_note(icon: &'static str, line: &'static str, action: Option<AnyElement>, cx: &App) -> Div {
    let palette = theme::palette(cx);
    note_column()
        .child(ui::mirai_icon(icon).text_color(palette.text_muted))
        .child(div().text_center().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_soft).child(line))
        .children(action)
}

enum Row {
    File(usize),
    Line { file: usize, line: usize },
}

impl SearchPanel {
    fn visible_rows(&self) -> Vec<Row> {
        let Some(outcome) = &self.outcome else { return Vec::new() };
        let mut rows = Vec::new();
        for (file_index, file) in outcome.files.iter().enumerate() {
            rows.push(Row::File(file_index));
            if !self.collapsed.contains(&file.path) {
                rows.extend((0..file.lines.len()).map(|line| Row::Line { file: file_index, line }));
            }
        }
        rows
    }

    pub(crate) fn render_results(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = self.visible_rows();
        let count = rows.len();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .px(LIST_INSET)
            .child(uniform_list("search-results", count, cx.processor(move |this, range: Range<usize>, _, cx| this.render_rows(&rows, range, cx))).track_scroll(&self.scroll).size_full())
            .vertical_scrollbar(&self.scroll)
    }

    fn render_rows(&self, rows: &[Row], range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(outcome) = &self.outcome else { return Vec::new() };
        range
            .filter_map(|index| match rows.get(index)? {
                Row::File(file) => {
                    let file = outcome.files.get(*file)?;
                    Some(self.render_file_row(index, file, cx).into_any_element())
                }
                Row::Line { file, line } => {
                    let file = outcome.files.get(*file)?;
                    Some(self.render_line_row(index, file, *line, cx).into_any_element())
                }
            })
            .collect()
    }

    fn render_file_row(&self, index: usize, file: &FileMatches, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let open = !self.collapsed.contains(&file.path);
        let (name, folder) = split_name(&file.relative);
        let path = file.path.clone();
        h_flex()
            .id(("search-file", index))
            .h(FILE_ROW_HEIGHT)
            .w_full()
            .px(px(8.))
            .gap_1()
            .items_center()
            .cursor_pointer()
            .rounded(ui::kit::tokens::radius_md())
            .hover(move |style| style.bg(palette.hover))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }).text_color(palette.text_muted))
            .child(div().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text).child(name))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(folder))
            .child(div().flex_none().font_family(theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(file.match_count.to_string()))
            .children(self.show_replace.then(|| {
                let replace_path = file.path.clone();
                let button = Button::new(("search-file-replace", index)).ghost().label("All").tooltip("Replace all in this file").on_click(cx.listener(move |this, _, _, cx| this.replace_in_file(replace_path.clone(), None, cx)));
                div().flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(button)
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_file(&path, cx)))
    }

    fn render_line_row(&self, index: usize, file: &FileMatches, line_index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let line = &file.lines[line_index];
        let highlight = HighlightStyle { background_color: Some(palette.amber.opacity(0.3)), ..Default::default() };
        let highlights = line.ranges.iter().map(|range| (range.clone(), highlight));
        let (path, line_number) = (file.path.clone(), line.line_number);
        h_flex()
            .id(("search-line", index))
            .h(LINE_ROW_HEIGHT)
            .w_full()
            .pl_4()
            .pr(px(8.))
            .gap_2()
            .items_center()
            .cursor_pointer()
            .rounded(ui::kit::tokens::radius_md())
            .hover(move |style| style.bg(palette.hover))
            .child(div().flex_none().w(LINE_NUMBER_WIDTH).text_size(ui::kit::tokens::text_ui_sm(cx)).text_right().font_family(theme::CODE_FONT).text_color(palette.text_muted).child(line_number.to_string()))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_soft).font_family(theme::CODE_FONT).child(StyledText::new(line.preview.clone()).with_highlights(highlights)))
            .children(self.show_replace.then(|| {
                let replace_path = path.clone();
                let button = Button::new(("search-line-replace", index)).ghost().label("Replace").tooltip("Replace on this line").on_click(cx.listener(move |this, _, _, cx| this.replace_in_file(replace_path.clone(), Some(line_number), cx)));
                div().flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(button)
            }))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SearchPanelEvent::OpenAt { path: path.clone(), line: line_number })))
    }
}

fn split_name(relative: &str) -> (String, String) {
    match relative.rsplit_once('/') {
        Some((folder, name)) => (name.to_string(), folder.to_string()),
        None => (relative.to_string(), String::new()),
    }
}
