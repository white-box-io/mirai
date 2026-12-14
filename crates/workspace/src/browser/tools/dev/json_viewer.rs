//! JSON viewer: turns a page that is JSON into a collapsible, coloured tree with Raw and Pretty views.

use gpui_kit::*;

use crate::MiraiWindow;

const OVERLAY_KIT: &str = include_str!("../../scripts/tools/overlay_kit.js");
const SCRIPT: &str = include_str!("../../scripts/tools/json_viewer.js");

impl MiraiWindow {
    pub(crate) fn browser_tool_json_viewer(&mut self, id: u32, _window: &mut Window, _cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        engine.focus_window();
        engine.run_script(&format!("{OVERLAY_KIT}\n{SCRIPT}\nwindow.__miraiTools && window.__miraiTools.json && window.__miraiTools.json.toggle();"));
    }
}
