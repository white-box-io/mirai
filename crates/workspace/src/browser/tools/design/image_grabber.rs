//! Image grabber: a panel listing every image on the page with Download and Copy URL.

use gpui_kit::*;

use crate::MiraiWindow;

const SCRIPT: &str = include_str!("../../scripts/tools/image_grabber.js");

impl MiraiWindow {
    pub(crate) fn browser_tool_image_grabber(&mut self, id: u32, _window: &mut Window, _cx: &mut Context<Self>) {
        self.run_page_tool(id, SCRIPT, "imageGrabber");
    }
}
