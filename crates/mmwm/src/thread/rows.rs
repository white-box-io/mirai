//! The timeline's plain rows: your message (a soft box with the time), the agent's answer (markdown with
//! Copy and Branch from here), errors and notes, and the IN/OUT and diff boxes a step opens into.

use agent::changes::{DiffLineKind, FileChange};
use agent::thread::{ChatItem, ToolDetails};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::look;

/// Lines an opened IN or OUT shows before "N more lines".
pub const OPEN_IO_LINES: usize = 40;
/// Changed lines an opened diff shows.
pub const OPEN_DIFF_LINES: usize = 80;

/// What a row needs beyond its item, copied out of the hub.
pub struct RowContext {
    pub thread_id: String,
    pub sent_label: Option<String>,
}

pub fn markdown(thread_id: &str, index: usize, text: &str, size: f32) -> impl IntoElement + use<> {
    TextView::markdown(SharedString::from(format!("mmwm-{thread_id}-{index}")), text.to_string()).selectable(true).text_size(px(size))
}

/// Your message: the time above, right-aligned, then a soft box.
pub fn user_message(text: &str, sent: Option<String>, cx: &App) -> Div {
    v_flex()
        .w_full()
        .pt(px(14.))
        .pb(px(10.))
        .gap(px(4.))
        .children(sent.map(|sent| h_flex().justify_end().child(look::mono_text(sent, 11., look::muted(cx), cx))))
        .child(div().w_full().px(px(12.)).py(px(8.)).bg(look::soft_fill(cx)).border_1().border_color(look::box_edge(cx)).text_size(px(13.)).child(text.to_string()))
}

/// A one-line note or error, outside any group.
pub fn plain_item(index: usize, item: &ChatItem, row: &RowContext, cx: &App) -> AnyElement {
    match item {
        ChatItem::User(text) => user_message(text, row.sent_label.clone(), cx).into_any_element(),
        ChatItem::Agent(text) | ChatItem::Cached { text, .. } => div().pb(px(6.)).child(markdown(&row.thread_id, index, text, 13.)).into_any_element(),
        ChatItem::Error(text) => h_flex()
            .gap(px(8.))
            .items_start()
            .pb(px(8.))
            .child(ui::mirai_icon("triangle-alert").size(px(14.)).text_color(look::red(cx)))
            .child(div().flex_1().min_w_0().text_size(px(13.)).text_color(look::red(cx)).child(text.clone()))
            .into_any_element(),
        ChatItem::Note(text) => note_line(text, cx).into_any_element(),
        ChatItem::Plan(text) => div().pb(px(6.)).child(markdown(&row.thread_id, index, text, 12.5)).into_any_element(),
        ChatItem::Compacted(_) => note_line("Earlier chat compacted", cx).into_any_element(),
        ChatItem::Checks { results, skipped } => div().pb(px(6.)).child(ui::checks_line(results, skipped, cx)).into_any_element(),
        ChatItem::Thought(text) => note_line(text.lines().next().unwrap_or_default(), cx).into_any_element(),
        ChatItem::Tool { title, .. } => note_line(title, cx).into_any_element(),
    }
}

pub fn note_line(text: &str, cx: &App) -> Div {
    div().pb(px(6.)).text_size(px(12.)).text_color(look::muted(cx)).child(text.to_string())
}

/// The first `count` lines and how many more there are.
pub fn first_lines(text: &str, count: usize) -> (String, usize) {
    let all: Vec<&str> = text.trim().lines().collect();
    let shown = all.iter().take(count).copied().collect::<Vec<_>>().join("\n");
    (shown, all.len().saturating_sub(count))
}

fn more_line(more: usize, cx: &App) -> Option<Div> {
    (more > 0).then(|| look::mono_text(format!("{more} more lines"), 10.5, look::faint(cx), cx).px(px(10.)).pb(px(6.)))
}

/// IN and OUT of a call.
pub fn io_box(details: &ToolDetails, cx: &App) -> Div {
    let section = |label: &'static str, text: &str| {
        let (shown, more) = first_lines(text, OPEN_IO_LINES);
        v_flex()
            .child(
                h_flex()
                    .items_start()
                    .gap(px(12.))
                    .px(px(10.))
                    .py(px(6.))
                    .child(look::mono_text(label, 10., look::muted(cx), cx).w(px(26.)).flex_none().pt(px(1.)))
                    .child(div().flex_1().min_w_0().font_family(look::mono(cx)).text_size(px(11.5)).child(shown)),
            )
            .children(more_line(more, cx))
    };
    v_flex()
        .bg(look::soft_fill(cx))
        .border_1()
        .border_color(look::box_edge(cx))
        .when(!details.input.trim().is_empty(), |column| column.child(section("IN", &details.input)))
        .when(!details.input.trim().is_empty() && !details.output.trim().is_empty(), |column| column.child(div().h(px(1.)).bg(look::box_edge(cx))))
        .when(!details.output.trim().is_empty(), |column| column.child(section("OUT", &details.output)))
}

/// The changed lines of an edit: `-` rows red, `+` rows green.
pub fn diff_box(change: &FileChange, cx: &App) -> Div {
    let changed: Vec<&(DiffLineKind, String)> = change.lines.iter().filter(|(kind, _)| matches!(kind, DiffLineKind::Added | DiffLineKind::Removed)).collect();
    let more = changed.len().saturating_sub(OPEN_DIFF_LINES);
    v_flex()
        .border_1()
        .border_color(look::box_edge(cx))
        .font_family(look::mono(cx))
        .text_size(px(11.5))
        .children(changed.into_iter().take(OPEN_DIFF_LINES).map(|(kind, text)| {
            let (sign, fill) = match kind {
                DiffLineKind::Added => ("+", look::green(cx).opacity(0.09)),
                _ => ("-", look::red(cx).opacity(0.08)),
            };
            h_flex().px(px(10.)).py(px(1.)).gap(px(12.)).bg(fill).child(div().w(px(8.)).flex_none().text_color(look::muted(cx)).child(sign)).child(div().min_w_0().truncate().child(text.trim_end().to_string()))
        }))
        .children(more_line(more, cx).map(|line| line.pt(px(6.))))
}

/// The change an edit tool made: the file whose path the call names.
pub fn change_for_tool<'a>(changes: &'a [FileChange], details: &ToolDetails, title: &str) -> Option<&'a FileChange> {
    let named = details.input.trim().replace('\\', "/");
    changes.iter().find(|change| {
        let path = change.path.replace('\\', "/");
        (!named.is_empty() && (path.ends_with(&named) || named.ends_with(&path))) || title.replace('\\', "/").contains(&path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn long_text_is_cut_and_counted() {
        assert_eq!(first_lines("a\nb\nc\nd", 3), ("a\nb\nc".to_string(), 1));
        assert_eq!(first_lines("a", 3), ("a".to_string(), 0));
    }
}
