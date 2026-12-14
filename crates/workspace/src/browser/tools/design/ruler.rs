//! Ruler and spacing: hover shows an element's size; hold Alt over a second element for the gap between them.

use gpui_kit::*;

use crate::MiraiWindow;

const SCRIPT: &str = include_str!("../../scripts/tools/ruler.js");

impl MiraiWindow {
    pub(crate) fn browser_tool_ruler(&mut self, id: u32, _window: &mut Window, _cx: &mut Context<Self>) {
        self.run_page_tool(id, SCRIPT, "ruler");
    }
}
