//! VS Code's `editor.rulers`: a thin vertical line at each chosen column (80, 120, ...), drawn over the editor.
//! The code font is monospaced, so a column sits at the text's left edge plus that many character widths.

use super::*;

/// Where a ruler stands, in pixels from the editor's left edge: past the gutter, `column` characters in, moved
/// with the horizontal scroll (a negative offset when scrolled right).
pub(crate) fn ruler_x(gutter: f32, character_width: f32, column: usize, scroll_x: f32) -> f32 {
    gutter + character_width * column as f32 + scroll_x
}

impl EditorPane {
    pub(super) fn render_rulers(&self, window: &mut Window, cx: &App) -> Vec<AnyElement> {
        if self.options.rulers.is_empty() {
            return Vec::new();
        }
        let Some(file) = self.files.get(self.active) else { return Vec::new() };
        let state = file.editor.read(cx);
        let Some(gutter) = state.text_origin_offset() else { return Vec::new() };
        let font_size = px(self.options.effective_font_size());
        let font_id = window.text_system().resolve_font(&font(self.options.effective_font_family()));
        let Ok(advance) = window.text_system().advance(font_id, font_size, 'm') else { return Vec::new() };
        let scroll_x = f32::from(state.scroll_offset().x);
        let color = cx.theme().border;
        self.options
            .rulers
            .iter()
            .map(|&column| ruler_x(f32::from(gutter), f32::from(advance.width), column, scroll_x))
            .filter(|&x| x > f32::from(gutter))
            .map(|x| div().absolute().top_0().bottom_0().left(px(x)).w(px(1.)).bg(color).into_any_element())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn rulers_move_with_the_scroll() {
        assert_eq!(ruler_x(40., 8., 80, 0.), 680.);
        assert_eq!(ruler_x(40., 8., 80, -100.), 580.);
    }
}
