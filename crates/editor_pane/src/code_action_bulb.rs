//! Floating lightbulb at the left of the gutter on the cursor line when it has a diagnostic.

use gpui_component::input::RopeExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::EditorPane;

const BULB_SIZE: f32 = 16.;
const BULB_GAP: f32 = 2.;

impl EditorPane {
    pub(crate) fn render_code_action_bulb(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_diagnostic_at_cursor(cx) {
            return None;
        }
        let area = self.text_area.get();
        let file = self.files.get(self.active)?;
        let state = file.editor.read(cx);
        let line = state.cursor_position().line;
        let line_start = state.text().line_start_offset(line as usize);
        let bounds = state.range_to_bounds(&(line_start..line_start))?;
        if bounds.top() < area.top() || bounds.bottom() > area.bottom() {
            return None;
        }
        let left = BULB_GAP;
        let top = f32::from(bounds.top() - area.origin.y) + (f32::from(bounds.size.height) - BULB_SIZE) / 2.;
        let warning = cx.theme().warning;
        let bulb = div()
            .id("quick-fix-bulb")
            .absolute()
            .left(px(left))
            .top(px(top))
            .size(px(BULB_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Quick fix (Ctrl+.)").build(window, cx))
            .on_click(cx.listener(|this, _, window, cx| this.show_quick_fixes(window, cx)))
            .child(ui::mirai_icon("lightbulb").text_color(warning).size(px(BULB_SIZE - 2.)));
        Some(bulb.into_any_element())
    }
}
