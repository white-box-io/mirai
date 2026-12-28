//! The chat's plain rows: your message in a raised box with its time, the answer as reading text, errors and
//! notes, and the IN/OUT and diff boxes a step opens into.

use agent::changes::{DiffLineKind, FileChange};
use agent::thread::{ChatItem, ToolDetails};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::gutter_row;
use super::row_data::PromptData;
use crate::look;

/// Lines an opened IN or OUT shows before "N more lines".
const OPEN_IO_LINES: usize = 40;
/// Changed lines an opened diff shows.
const OPEN_DIFF_LINES: usize = 80;

pub(crate) fn markdown(id: String, text: &str, size: Pixels) -> TextView {
    TextView::markdown(SharedString::from(id), text.to_string())
        .selectable(true)
        .text_size(size)
        // Links and file paths open inside Mirai: files in its editor, web pages in its browser tab.
        .on_link_click(|url, _, window, cx| ui::open_in_mirai(url, window, cx))
        .code_block_actions(|block, window, cx| ui::mermaid_block::code_block_actions(block.lang(), &block.code(), window, cx))
        .code_block_view(|block, window, cx| ui::mermaid_block::view(block.lang(), &block.code(), window, cx))
}

pub fn reading_text(thread_id: &str, index: usize, text: &str, _: &App) -> Div {
    div().line_height(px(22.)).child(markdown(format!("mmwm-{thread_id}-{index}"), text, look::TEXT_READING))
}

pub fn prompt_row(prompt: &PromptData, cx: &App) -> Div {
    let words = look::card(cx).min_w_0().px(px(12.)).py(px(8.)).border_color(look::box_edge(cx)).text_size(look::TEXT_READING).line_height(px(22.)).text_color(look::ink(cx)).child(prompt.words.clone());
    let joined = prompt.steered.then(|| look::number("picked up mid-turn", look::muted(cx), cx).pt(px(5.)));
    let pictures = (!prompt.pictures.is_empty()).then(|| h_flex().flex_wrap().gap(px(8.)).children(prompt.pictures.iter().map(|path| crate::composer::thumb(path, cx))));
    let content = v_flex().gap(px(8.)).child(h_flex().items_start().gap(px(12.)).child(words).children(joined)).children(pictures);
    let row = gutter_row(prompt.time.clone(), content, cx).pb(px(12.));
    div().w_full().when(prompt.starts_turn, |turn| turn.mt(px(12.)).pt(px(20.)).border_t_1().border_color(look::hairline(cx))).child(row)
}

fn error_line(text: &str, cx: &App) -> Div {
    let icon = ui::mirai_icon("triangle-alert").text_color(look::red(cx));
    h_flex().gap(px(8.)).items_start().pb(px(10.)).child(div().pt(px(3.)).child(icon)).child(div().flex_1().min_w_0().text_color(look::red(cx)).child(text.to_string()))
}

pub fn plain_item(thread_id: &str, index: usize, item: &ChatItem, cx: &App) -> AnyElement {
    match item {
        ChatItem::User(text) | ChatItem::Agent(text) | ChatItem::Cached { text, .. } | ChatItem::Plan(text) => reading_text(thread_id, index, text, cx).pb(px(8.)).into_any_element(),
        ChatItem::Error(text) => error_line(text, cx).into_any_element(),
        ChatItem::Note(text) => note_line(text, cx).into_any_element(),
        ChatItem::Compacted(_) => note_line("Earlier chat compacted", cx).into_any_element(),
        ChatItem::Checks { results, skipped } => div().pb(px(8.)).child(ui::checks_line(results, skipped, cx)).into_any_element(),
        ChatItem::Thought(text) => note_line(text.lines().next().unwrap_or_default(), cx).into_any_element(),
        ChatItem::Tool { title, .. } => note_line(title, cx).into_any_element(),
    }
}

pub fn note_line(text: &str, cx: &App) -> Div {
    look::small(text.to_string(), cx).pb(px(8.))
}

/// The first `count` lines and how many more there are.
fn first_lines(text: &str, count: usize) -> (String, usize) {
    let mut lines = text.trim().lines();
    let shown = lines.by_ref().take(count).collect::<Vec<_>>().join("\n");
    (shown, lines.count())
}

fn more_line(more: usize, cx: &App) -> Option<Div> {
    (more > 0).then(|| look::number(format!("{more} more lines"), look::muted(cx), cx).px(px(12.)).pb(px(8.)))
}

/// IN and OUT of a call.
pub fn io_box(details: &ToolDetails, cx: &App) -> Div {
    let section = |label: &'static str, text: &str| {
        let (shown, more) = first_lines(text, OPEN_IO_LINES);
        let line = h_flex().items_start().gap(px(12.)).px(px(12.)).py(px(8.)).child(look::number(label, look::muted(cx), cx).w(px(26.)).pt(px(1.))).child(look::code(shown, look::ink(cx), cx).flex_1().min_w_0());
        v_flex().child(line).children(more_line(more, cx))
    };
    let (has_input, has_output) = (!details.input.trim().is_empty(), !details.output.trim().is_empty());
    look::card(cx)
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(look::soft_fill(cx))
        .when(has_input, |column| column.child(section("IN", &details.input)))
        .when(has_input && has_output, |column| column.child(div().h(px(1.)).bg(look::hairline(cx))))
        .when(has_output, |column| column.child(section("OUT", &details.output)))
}

/// The changed lines of an edit: `−` rows red, `+` rows green.
pub fn diff_box(change: &FileChange, cx: &App) -> Div {
    let changed = || change.lines.iter().filter(|(kind, _)| matches!(kind, DiffLineKind::Added | DiffLineKind::Removed));
    let more = changed().count().saturating_sub(OPEN_DIFF_LINES);
    let line = |(kind, text): &(DiffLineKind, String)| {
        let palette = theme::palette(cx);
        let (sign, color, fill) = if *kind == DiffLineKind::Added { ("+", palette.green, palette.added_fill) } else { ("−", palette.red, palette.removed_fill) };
        let sign = div().w(px(8.)).flex_none().text_color(color).child(sign);
        h_flex().px(px(12.)).py(px(1.)).gap(px(12.)).bg(fill).child(sign).child(div().min_w_0().truncate().child(text.trim_end().to_string()))
    };
    look::card(cx)
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(look::soft_fill(cx))
        .font_family(look::mono(cx))
        .text_size(look::TEXT_CODE)
        .children(changed().take(OPEN_DIFF_LINES).map(line))
        .children(more_line(more, cx).map(|line| line.pt(px(6.))))
}

#[cfg(test)]
mod tests {
    use super::first_lines;

    #[::core::prelude::v1::test]
    fn long_text_is_cut_and_counted() {
        assert_eq!(first_lines("a\nb\nc\nd", 3), ("a\nb\nc".to_string(), 1));
        assert_eq!(first_lines("a", 3), ("a".to_string(), 0));
    }
}
