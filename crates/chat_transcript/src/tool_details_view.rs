//! A tool call row with a closed "Input / Output" fold under it. Nothing of the output is laid out until it is opened.

use agent::thread::{ChatItem, ToolDetails};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use super::{ChatList, ChatListOf};

const OUTPUT_LINES_SHOWN: usize = 40;
const OPEN_KEY_BASE: usize = usize::MAX / 2;
const SHOW_ALL_KEY_BASE: usize = usize::MAX / 4;

/// The first `limit` lines of `text`, and how many lines were left out.
pub(crate) fn first_lines(text: &str, limit: usize, show_all: bool) -> (String, usize) {
    let total = text.lines().count();
    if show_all || total <= limit {
        return (text.to_string(), 0);
    }
    (text.lines().take(limit).collect::<Vec<_>>().join("\n"), total - limit)
}

impl ChatList {
    /// A tool call: its one-line row, plus the fold when the call has input or output.
    pub(super) fn tool_item<V: 'static>(&self, index: usize, item: &ChatItem, thread_id: &str, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> AnyElement {
        let row_element = ui::chat_item(index, item, None, thread_id, &self.open_path, Vec::new(), cx);
        let ChatItem::Tool { details, .. } = item else { return row_element };
        if details.is_empty() {
            return row_element;
        }
        let open = self.open_groups.contains(&(thread_id.to_string(), OPEN_KEY_BASE + index));
        let mut block = v_flex().w_full().gap_1().child(row_element).child(self.details_header(index, open, row, of, cx));
        if open {
            block = block.child(self.details_body(index, details, thread_id, row, of, cx));
        }
        block.into_any_element()
    }

    fn details_header<V: 'static>(&self, index: usize, open: bool, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
        let theme = cx.theme().clone();
        h_flex()
            .id(SharedString::from(format!("{}-tool-details-{index}", self.id_prefix)))
            .gap_1p5()
            .items_center()
            .cursor_pointer()
            .text_size(ui::kit::scale::TypeStyle::Small.size(cx))
            .text_color(theme.muted_foreground)
            .hover(|style| style.text_color(theme.foreground))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }))
            .child("Input / Output")
            .on_click(cx.listener(move |view, _, _, cx| {
                of(view).toggle_group(OPEN_KEY_BASE + index, row);
                cx.notify();
            }))
    }

    fn details_body<V: 'static>(&self, index: usize, details: &ToolDetails, thread_id: &str, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
        let show_all = self.open_groups.contains(&(thread_id.to_string(), SHOW_ALL_KEY_BASE + index));
        let mut body = v_flex().w_full().gap_2().pl_4();
        if !details.input.is_empty() {
            body = body.child(self.detail_section("Input", &details.input, cx));
        }
        if !details.output.is_empty() {
            let (shown, hidden) = first_lines(&details.output, OUTPUT_LINES_SHOWN, show_all);
            body = body.child(self.detail_section("Output", &shown, cx));
            if hidden > 0 {
                body = body.child(self.show_more_button(index, hidden, row, of, cx));
            }
        }
        body
    }

    fn detail_section<V: 'static>(&self, label: &str, text: &str, cx: &mut Context<V>) -> impl IntoElement + use<V> {
        let theme = cx.theme().clone();
        v_flex()
            .w_full()
            .gap_1()
            .child(div().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(theme.muted_foreground).child(label.to_string()))
            .child(
                div()
                    .w_full()
                    .px_3()
                    .py_2()
                    .bg(theme.muted)
                    .border_1()
                    .border_color(theme.border)
                    .font_family(theme.mono_font_family.clone())
                    .text_size(ui::kit::scale::TypeStyle::Small.size(cx))
                    .text_color(theme.foreground)
                    .child(text.to_string()),
            )
    }

    fn show_more_button<V: 'static>(&self, index: usize, hidden: usize, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
        let theme = cx.theme().clone();
        div()
            .id(SharedString::from(format!("{}-tool-more-{index}", self.id_prefix)))
            .cursor_pointer()
            .text_size(ui::kit::scale::TypeStyle::Small.size(cx))
            .text_color(theme.muted_foreground)
            .hover(|style| style.text_color(theme.foreground))
            .child(format!("Show more ({hidden} lines)"))
            .on_click(cx.listener(move |view, _, _, cx| {
                of(view).toggle_group(SHOW_ALL_KEY_BASE + index, row);
                cx.notify();
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::first_lines;

    #[::core::prelude::v1::test]
    fn short_text_is_whole() {
        assert_eq!(first_lines("a\nb", 40, false), ("a\nb".to_string(), 0));
    }

    #[::core::prelude::v1::test]
    fn long_text_is_cut_and_counted() {
        let text = (0..50).map(|line| line.to_string()).collect::<Vec<_>>().join("\n");
        let (shown, hidden) = first_lines(&text, 40, false);
        assert_eq!((shown.lines().count(), hidden), (40, 10));
        assert_eq!(first_lines(&text, 40, true).1, 0);
    }
}
