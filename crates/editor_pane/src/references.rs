//! The list of places a symbol is used: rows grouped by file, and how the list is drawn.

use crate::EditorPane;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use ui::kit::shell::icon_button::small_icon_button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lsp_types::Position;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub const MAX_REFERENCES: usize = 500;
const PREVIEW_CHARS: usize = 200;
const LIST_HEIGHT: Pixels = px(240.);
const LINE_NUMBER_WIDTH: Pixels = px(36.);

pub enum ReferenceRow {
    /// A heading over a group of files, like "Supertypes".
    Section(String),
    File { name: String, folder: String },
    Line { path: PathBuf, position: Position, preview: String },
    /// A line of code shown as it stands, indent kept (Peek Definition); `focus` marks the definition's own line.
    Code { path: PathBuf, position: Position, text: String, focus: bool },
}

pub struct ReferenceList {
    title: String,
    rows: Rc<Vec<ReferenceRow>>,
    scroll: UniformListScrollHandle,
}

impl ReferenceList {
    pub fn new(symbol: String, count: usize, rows: Vec<ReferenceRow>) -> Self {
        Self::titled(format!("References to {symbol}: {count}"), rows)
    }

    /// A list with its own title, used by the caller and type hierarchy views.
    pub fn titled(title: String, rows: Vec<ReferenceRow>) -> Self {
        Self { title, rows: Rc::new(rows), scroll: UniformListScrollHandle::new() }
    }
}

/// Sorts the places by file and position and groups them under one header row per file.
/// `line_text` gives the text of a line, shown as the preview.
pub fn group_references(mut places: Vec<(PathBuf, Position)>, root: &Path, mut line_text: impl FnMut(&Path, u32) -> String) -> Vec<ReferenceRow> {
    places.sort_by(|first, second| (&first.0, first.1.line, first.1.character).cmp(&(&second.0, second.1.line, second.1.character)));
    places.dedup();
    let mut rows = Vec::new();
    let mut current: Option<PathBuf> = None;
    for (path, position) in places {
        if current.as_ref() != Some(&path) {
            let (name, folder) = split_name(&relative_text(&path, root));
            rows.push(ReferenceRow::File { name, folder });
            current = Some(path.clone());
        }
        let preview = preview_of(&line_text(&path, position.line));
        rows.push(ReferenceRow::Line { path, position, preview });
    }
    rows
}

pub(crate) fn relative_text(path: &Path, root: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

pub(crate) fn split_name(relative: &str) -> (String, String) {
    match relative.rsplit_once('/') {
        Some((folder, name)) => (name.to_string(), folder.to_string()),
        None => (relative.to_string(), String::new()),
    }
}

fn preview_of(line: &str) -> String {
    line.trim().chars().take(PREVIEW_CHARS).collect()
}

pub fn render_references(list: &ReferenceList, cx: &mut Context<EditorPane>) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let rows = list.rows.clone();
    let title = list.title.clone();
    let header = h_flex()
        .h(theme::sizes::PANEL_HEADER_HEIGHT)
        .flex_none()
        .px_2()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(theme.border)
        .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).child(title))
        .child(small_icon_button("references-close", "close", cx).tooltip("Close").on_click(cx.listener(|pane, _, window, cx| pane.close_overlay(window, cx))));
    let body = div().relative().flex_1().min_h_0().child(
        uniform_list("reference-rows", rows.len(), cx.processor(move |_, range: Range<usize>, _, cx| render_rows(&rows, range, cx))).track_scroll(&list.scroll).size_full(),
    );
    v_flex().absolute().left_0().right_0().bottom_0().h(LIST_HEIGHT).occlude().bg(theme.popover).border_t_1().border_color(theme.border).child(header).child(body.vertical_scrollbar(&list.scroll))
}

fn render_rows(rows: &[ReferenceRow], range: Range<usize>, cx: &mut Context<EditorPane>) -> Vec<AnyElement> {
    range.filter_map(|index| rows.get(index).map(|row| render_row(index, row, cx))).collect()
}

fn render_row(index: usize, row: &ReferenceRow, cx: &mut Context<EditorPane>) -> AnyElement {
    let theme = cx.theme().clone();
    match row {
        ReferenceRow::Section(label) => h_flex()
            .id(("reference-section", index))
            .h(theme::sizes::ROW_HEIGHT)
            .w_full()
            .px_2()
            .items_center()
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(label.clone()))
            .into_any_element(),
        ReferenceRow::File { name, folder } => h_flex()
            .id(("reference-file", index))
            .h(theme::sizes::ROW_HEIGHT)
            .w_full()
            .px_2()
            .gap_2()
            .items_center()
            .child(div().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(name.clone()))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(folder.clone()))
            .into_any_element(),
        ReferenceRow::Code { path, position, text, focus } => {
            let (path, position) = (path.clone(), *position);
            h_flex()
                .id(("reference-code", index))
                .h(theme::sizes::ROW_HEIGHT)
                .w_full()
                .pl_2()
                .pr_2()
                .gap_2()
                .items_center()
                .cursor_pointer()
                .when(*focus, |row| row.bg(theme.list_active))
                .hover(|style| style.bg(theme.list_hover))
                .child(div().flex_none().w(LINE_NUMBER_WIDTH).text_size(ui::kit::tokens::text_ui_sm(cx)).text_right().text_color(theme.muted_foreground).child((position.line + 1).to_string()))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(theme::CODE_FONT).child(text.replace('\t', "    ")))
                .on_click(cx.listener(move |pane, _, window, cx| pane.open_at(path.clone(), Some(position), window, cx)))
                .into_any_element()
        }
        ReferenceRow::Line { path, position, preview } => {
            let (path, position) = (path.clone(), *position);
            h_flex()
                .id(("reference-line", index))
                .h(theme::sizes::ROW_HEIGHT)
                .w_full()
                .pl_6()
                .pr_2()
                .gap_2()
                .items_center()
                .cursor_pointer()
                .hover(|style| style.bg(theme.list_hover))
                .child(div().flex_none().w(LINE_NUMBER_WIDTH).text_size(ui::kit::tokens::text_ui_sm(cx)).text_right().text_color(theme.muted_foreground).child((position.line + 1).to_string()))
                .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(theme::CODE_FONT).child(preview.clone()))
                .on_click(cx.listener(move |pane, _, window, cx| pane.open_at(path.clone(), Some(position), window, cx)))
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PREVIEW_CHARS, ReferenceRow, group_references, preview_of};
    use lsp_types::Position;
    use std::path::{Path, PathBuf};

    fn place(path: &str, line: u32) -> (PathBuf, Position) {
        (PathBuf::from(path), Position::new(line, 0))
    }

    #[test]
    fn places_group_under_one_header_per_file_in_order() {
        let places = vec![place("C:/p/src/b.rs", 4), place("C:/p/a.rs", 9), place("C:/p/src/b.rs", 1), place("C:/p/a.rs", 9)];
        let rows = group_references(places, Path::new("C:/p"), |_, line| format!("  line {line}  "));
        let labels: Vec<String> = rows
            .iter()
            .map(|row| match row {
                ReferenceRow::Section(label) => format!("section {label}"),
                ReferenceRow::File { name, folder } => format!("file {name} [{folder}]"),
                ReferenceRow::Line { position, preview, .. } => format!("{} {preview}", position.line),
                ReferenceRow::Code { position, text, .. } => format!("{} {text}", position.line),
            })
            .collect();
        assert_eq!(labels, ["file a.rs []", "9 line 9", "file b.rs [src]", "1 line 1", "4 line 4"]);
    }

    #[test]
    fn previews_are_trimmed_and_cut() {
        assert_eq!(preview_of("    let x = 1;\n"), "let x = 1;");
        assert_eq!(preview_of(&"y".repeat(500)).len(), PREVIEW_CHARS);
    }
}
