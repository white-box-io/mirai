//! Font finder: hover shows the font family, click pins a card with size, weight, line height and colour.

use gpui_kit::*;

use crate::MiraiWindow;

const SCRIPT: &str = include_str!("../../scripts/tools/font_finder.js");

impl MiraiWindow {
    pub(crate) fn browser_tool_font_finder(&mut self, id: u32, _window: &mut Window, _cx: &mut Context<Self>) {
        self.run_page_tool(id, SCRIPT, "fontFinder");
    }
}
