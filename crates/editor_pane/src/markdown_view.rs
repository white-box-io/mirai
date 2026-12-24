//! Markdown shown rendered; markdown files open as text and switch with the Preview button.

use gpui_kit::component::h_flex;
use gpui_kit::component::text::TextView;
use gpui_kit::*;
use std::path::Path;

use crate::EditorPane;

pub fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

impl EditorPane {
    /// The text view scrolls itself and draws only the blocks on screen, so long files stay fast.
    pub(crate) fn render_markdown_view(&self, id: &'static str, text: &SharedString) -> AnyElement {
        let content = TextView::markdown(id, text.clone())
            .scrollable(true)
            .selectable(true)
            .text_sm()
            .code_block_actions(|block, window, cx| {
                gpui_kit::component::h_flex()
                    .gap_1()
                    .items_center()
                    .children(ui::mermaid_block::back_to_diagram(block.lang(), &block.code(), window, cx))
                    .child(ui::code_block_bar(block.lang(), block.code().to_string(), window, cx))
            })
            .code_block_view(|block, window, cx| ui::mermaid_block::view(block.lang(), &block.code(), window, cx));
        let page = div().size_full().max_w(::theme::sizes::READING_WIDTH).px_6().pt_4().child(content);
        h_flex().flex_1().min_h_0().w_full().justify_center().child(page).into_any_element()
    }
}
