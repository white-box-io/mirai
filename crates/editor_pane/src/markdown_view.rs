//! Markdown shown rendered; markdown files open as text and switch with the Preview button.

use gpui_kit::component::text::TextView;
use gpui_kit::*;
use std::path::Path;

use crate::EditorPane;

pub fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

impl EditorPane {
    pub(crate) fn render_markdown_view(&self, text: &SharedString) -> AnyElement {
        let content = TextView::markdown("markdown-view", text.clone()).selectable(true).text_sm();
        div()
            .id("markdown-view")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .child(div().w_full().max_w(::theme::sizes::READING_WIDTH).px_6().py_4().child(content))
            .into_any_element()
    }
}
