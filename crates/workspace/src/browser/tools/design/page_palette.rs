//! Page colours and fonts: a panel on the page listing every colour and font family in use.

use gpui_kit::*;

use crate::MiraiWindow;

const SCRIPT: &str = include_str!("../../scripts/tools/page_palette.js");

impl MiraiWindow {
    pub(crate) fn browser_tool_page_palette(&mut self, id: u32, _window: &mut Window, _cx: &mut Context<Self>) {
        self.run_page_tool(id, SCRIPT, "pagePalette");
    }
}
