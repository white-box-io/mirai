//! The chat's plain rows: your message in a raised box with its time, the answer as reading text, errors and
//! notes, and the IN/OUT and diff boxes a step opens into.

use agent::thread::ChatItem;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::gutter_row;
use super::row_data::PromptData;
use crate::look;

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
    // The same bubble as the main chat.
    let words = ui::user_bubble(cx).text_size(look::TEXT_READING).line_height(px(22.)).child(prompt.words.clone());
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
