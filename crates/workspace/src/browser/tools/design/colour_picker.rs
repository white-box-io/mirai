//! Colour picker: the page's EyeDropper, or a hover pick. The hex goes on the clipboard (see `tools/messages.rs`).

use gpui_kit::*;

use crate::MiraiWindow;

const SCRIPT: &str = include_str!("../../scripts/tools/colour_picker.js");

impl MiraiWindow {
    pub(crate) fn browser_tool_colour_picker(&mut self, id: u32, _window: &mut Window, _cx: &mut Context<Self>) {
        self.run_page_tool(id, SCRIPT, "colourPicker");
    }
}
