//! The "Inspect" tools that draw over the page: colour picker, font finder, ruler. Each one is a page script in
//! `scripts/tools/` that draws in a shadow-DOM overlay; a click on the menu item runs the script's `toggle()`.

mod colour_picker;
mod font_finder;
mod ruler;

use crate::MiraiWindow;

const OVERLAY_KIT: &str = include_str!("../../scripts/tools/overlay_kit.js");

impl MiraiWindow {
    /// Loads the shared overlay kit and the tool's script into the page, then toggles the tool.
    fn run_page_tool(&mut self, id: u32, tool_script: &str, tool_name: &str) {
        let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.clone()) else { return };
        engine.focus_window();
        engine.run_script(&format!("{OVERLAY_KIT}\n{tool_script}\nwindow.__miraiTools && window.__miraiTools.{tool_name} && window.__miraiTools.{tool_name}.toggle();"));
    }
}
