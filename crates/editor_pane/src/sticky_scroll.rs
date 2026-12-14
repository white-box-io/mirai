//! Sticky scroll like VS Code: while scrolled inside a class or function, its header line stays pinned
//! at the top of the editor (up to three levels).

use gpui_component::input::{Rope, RopeExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::EditorPane;
use crate::breadcrumbs::{declared_name, indent_of};

const MAX_STICKY: usize = 3;

/// (line number, text) of the declarations that enclose `top_line` and start above it, outermost first.
/// Reads only the lines it walks past, so scrolling a big file does not copy it every frame.
pub fn sticky_headers(text: &Rope, top_line: usize) -> Vec<(usize, String)> {
    let line_at = |index: usize| text.slice_line(index).to_string();
    if top_line >= text.lines_len() {
        return Vec::new();
    }
    let top = line_at(top_line);
    let top = top.as_str();
    let mut limit = if top.trim().is_empty() { usize::MAX } else { indent_of(top) + 1 };
    let mut headers = Vec::new();
    for index in (0..top_line).rev() {
        let owned_line = line_at(index);
        let line = owned_line.as_str();
        let trimmed = line.trim();
        let is_brace_or_comment = ["{", "}", "//", "#", "*", "/*"].iter().any(|start| trimmed.starts_with(start));
        if trimmed.is_empty() || is_brace_or_comment || indent_of(line) >= limit {
            continue;
        }
        if declared_name(line).is_some() {
            headers.insert(0, (index, line.trim_end().to_string()));
        }
        limit = indent_of(line);
        if limit == 0 {
            break;
        }
    }
    let skip = headers.len().saturating_sub(MAX_STICKY);
    headers.split_off(skip)
}

impl EditorPane {
    pub(crate) fn render_sticky_scroll(&self, cx: &App) -> Option<AnyElement> {
        if !self.sticky_scroll {
            return None;
        }
        let file = self.files.get(self.active)?;
        if file.read_only || file.heavy || file.markdown_view || file.image_view || file.is_pdf || file.is_audio {
            return None;
        }
        let state = file.editor.read(cx);
        let top_line = state.first_visible_line().filter(|line| *line > 0)?;
        let line_height = state.line_height()?;
        let gutter = state.gutter_width()?;
        let headers = sticky_headers(state.text(), top_line);
        if headers.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let rows = headers.into_iter().map(|(_, text)| {
            div().h(line_height).pl(gutter).pr_2().overflow_hidden().whitespace_nowrap().font_family(theme::CODE_FONT).text_size(px(theme::CODE_FONT_SIZE)).text_color(theme.muted_foreground).child(text.replace('\t', "    "))
        });
        Some(div().absolute().top_0().left_0().right_0().occlude().bg(theme.background).border_b_1().border_color(theme.border).children(rows).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn headers_enclose_the_top_line() {
        let text = "class Cart {\n    function add($i) {\n        $a = 1;\n        $b = 2;\n    }\n}\n";
        let text = &Rope::from(text);
        assert_eq!(sticky_headers(text, 3).iter().map(|(line, _)| *line).collect::<Vec<_>>(), vec![0, 1]);
        assert!(sticky_headers(text, 0).is_empty());
    }
}
