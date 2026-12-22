//! One chat item as a Claude Code style timeline row: a dot on a thin rail, then the text, a tool line
//! (`Read path`, `Task worker → agent`), an IN/OUT box, or a diff. Your messages sit in a box with the time.

use agent::changes::{DiffLineKind, FileChange};
use agent::thread::{ChatItem, ToolDetails};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::look;

const IO_LINES: usize = 3;
const DIFF_LINES: usize = 8;
const RAIL_WIDTH: Pixels = px(12.);

/// What a row needs beyond its item, copied out of the hub.
pub struct RowContext {
    pub thread_id: String,
    pub sent_label: Option<String>,
    /// The tool call the pending question is about.
    pub asking_tool: Option<String>,
    /// The file change an edit tool made, when one matches.
    pub edit: Option<FileChange>,
}

/// A row with a dot on the rail at its left.
pub fn rail_row(dot: Hsla, content: impl IntoElement, cx: &App) -> Div {
    let rail = div()
        .relative()
        .w(RAIL_WIDTH)
        .flex_none()
        .self_stretch()
        .child(div().absolute().top_0().bottom_0().left(px(3.)).w(px(1.)).bg(look::ink(cx).opacity(0.10)))
        .child(div().absolute().top(px(6.)).left_0().child(look::plain_dot(dot)));
    div().flex().flex_row().items_stretch().w_full().gap(px(10.)).child(rail).child(v_flex().flex_1().min_w_0().pb(px(10.)).gap(px(6.)).child(content))
}

pub fn render_item(index: usize, item: &ChatItem, row: &RowContext, cx: &App) -> AnyElement {
    match item {
        ChatItem::User(text) => user_message(text, row.sent_label.clone(), cx).into_any_element(),
        ChatItem::Agent(text) | ChatItem::Cached { text, .. } => rail_row(look::muted(cx), markdown(&row.thread_id, index, text), cx).into_any_element(),
        ChatItem::Tool { id, title, kind, status, details } => tool_row(id, title, kind, status, details, row, cx).into_any_element(),
        ChatItem::Error(text) => rail_row(look::red(cx), div().text_size(px(13.)).text_color(look::red(cx)).child(text.clone()), cx).into_any_element(),
        ChatItem::Note(text) => rail_row(look::faint(cx), div().text_size(px(12.)).text_color(look::muted(cx)).child(text.clone()), cx).into_any_element(),
        ChatItem::Plan(_) => rail_row(look::muted(cx), div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Plan written"), cx).into_any_element(),
        ChatItem::Compacted(_) => rail_row(look::faint(cx), div().text_size(px(12.)).text_color(look::muted(cx)).child("Earlier chat compacted"), cx).into_any_element(),
        ChatItem::Checks { results, skipped } => rail_row(look::muted(cx), ui::checks_line(results, skipped, cx), cx).into_any_element(),
        ChatItem::Thought(_) => div().into_any_element(),
    }
}

fn markdown(thread_id: &str, index: usize, text: &str) -> impl IntoElement + use<> {
    TextView::markdown(SharedString::from(format!("mmwm-{thread_id}-{index}")), text.to_string()).selectable(true).text_size(px(13.))
}

/// Your message: the time above, right-aligned, then a soft box.
fn user_message(text: &str, sent: Option<String>, cx: &App) -> Div {
    v_flex()
        .w_full()
        .pt(px(10.))
        .pb(px(12.))
        .gap(px(4.))
        .children(sent.map(|sent| h_flex().justify_end().child(look::mono_text(sent, 11., look::accent(cx), cx))))
        .child(div().w_full().px(px(12.)).py(px(8.)).bg(look::soft_fill(cx)).border_1().border_color(look::box_edge(cx)).text_size(px(13.)).child(text.to_string()))
}

/// "Read", "Edit", "Run", "Task" from the tool's kind and title.
fn tool_name(kind: &str, title: &str) -> String {
    match kind {
        "read" => "Read".into(),
        "edit" | "delete" | "move" => "Edit".into(),
        "execute" => "Run".into(),
        "search" => "Search".into(),
        "fetch" => "Fetch".into(),
        "think" => "Think".into(),
        _ => title.split_whitespace().next().unwrap_or("Tool").to_string(),
    }
}

/// The path, command or worker after the name: the call's input when it is one line, else the title.
fn tool_argument(name: &str, title: &str, details: &ToolDetails) -> String {
    let input = details.input.trim();
    if !input.is_empty() && !input.contains('\n') && input.len() < 160 {
        return input.to_string();
    }
    title.strip_prefix(name).map(str::trim).filter(|rest| !rest.is_empty()).unwrap_or(title).to_string()
}

fn tool_dot(id: &str, status: &str, row: &RowContext, cx: &App) -> Hsla {
    if row.asking_tool.as_deref() == Some(id) {
        return look::amber(cx);
    }
    match status {
        "completed" => look::green(cx),
        "failed" => look::red(cx),
        _ => look::blue(cx),
    }
}

fn tool_row(id: &str, title: &str, kind: &str, status: &str, details: &ToolDetails, row: &RowContext, cx: &App) -> Div {
    let name = tool_name(kind, title);
    let argument = tool_argument(&name, title, details);
    let head = h_flex()
        .gap(px(8.))
        .items_baseline()
        .min_w_0()
        .child(div().flex_none().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(name.clone()))
        .child(div().min_w_0().truncate().font_family(look::mono(cx)).text_size(px(12.)).text_color(look::accent(cx)).child(argument));
    let body = match (kind, &row.edit) {
        ("edit" | "delete" | "move", Some(change)) => Some(diff_box(change, cx).into_any_element()),
        ("read" | "search" | "think", _) => None,
        _ if !details.is_empty() => Some(io_box(details, cx).into_any_element()),
        _ => None,
    };
    rail_row(tool_dot(id, status, row, cx), v_flex().gap(px(6.)).child(head).children(body), cx)
}

fn first_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.trim().lines().take(count).collect();
    let more = text.trim().lines().count() > count;
    let mut joined = lines.join("\n");
    if more {
        joined.push_str(" …");
    }
    joined
}

/// IN and OUT of a call, a few lines each.
fn io_box(details: &ToolDetails, cx: &App) -> Div {
    let line = |label: &'static str, text: &str| {
        h_flex()
            .items_start()
            .gap(px(12.))
            .px(px(10.))
            .py(px(6.))
            .child(look::mono_text(label, 10., look::muted(cx), cx).w(px(26.)).flex_none().pt(px(1.)))
            .child(div().flex_1().min_w_0().font_family(look::mono(cx)).text_size(px(11.5)).child(first_lines(text, IO_LINES)))
    };
    v_flex()
        .bg(look::soft_fill(cx))
        .border_1()
        .border_color(look::box_edge(cx))
        .when(!details.input.trim().is_empty(), |column| column.child(line("IN", &details.input)))
        .when(!details.input.trim().is_empty() && !details.output.trim().is_empty(), |column| column.child(div().h(px(1.)).bg(look::box_edge(cx))))
        .when(!details.output.trim().is_empty(), |column| column.child(line("OUT", &details.output)))
}

/// The changed lines of an edit: `-` rows red, `+` rows green.
pub fn diff_box(change: &FileChange, cx: &App) -> Div {
    let changed = change.lines.iter().filter(|(kind, _)| matches!(kind, DiffLineKind::Added | DiffLineKind::Removed)).take(DIFF_LINES);
    v_flex().border_1().border_color(look::box_edge(cx)).font_family(look::mono(cx)).text_size(px(11.5)).children(changed.map(|(kind, text)| {
        let (sign, fill) = match kind {
            DiffLineKind::Added => ("+", look::green(cx).opacity(0.09)),
            _ => ("-", look::red(cx).opacity(0.08)),
        };
        h_flex().px(px(10.)).py(px(2.)).gap(px(12.)).bg(fill).child(div().w(px(8.)).flex_none().text_color(look::muted(cx)).child(sign)).child(div().min_w_0().truncate().child(text.trim_end().to_string()))
    }))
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

    // `gpui_kit::*` brings GPUI's own `test` macro; use the standard one by path.
    #[::core::prelude::v1::test]
    fn tool_rows_read_like_claude_code() {
        assert_eq!(tool_name("read", "Read file"), "Read");
        assert_eq!(tool_name("other", "Task strip-and-more"), "Task");
        let details = ToolDetails { input: "crates/workspace/src/activity_bar.rs".into(), output: String::new() };
        assert_eq!(tool_argument("Read", "Read file", &details), "crates/workspace/src/activity_bar.rs");
        assert_eq!(tool_argument("Task", "Task strip-and-more", &ToolDetails::default()), "strip-and-more");
    }

    #[::core::prelude::v1::test]
    fn long_output_is_cut_to_a_few_lines() {
        assert_eq!(first_lines("a\nb\nc\nd", 3), "a\nb\nc …");
        assert_eq!(first_lines("a", 3), "a");
    }
}
