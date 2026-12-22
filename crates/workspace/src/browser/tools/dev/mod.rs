//! "Test this page" tools of the Tools menu: JSON viewer, cookies and storage, user agent, JavaScript / CSS
//! switches, open on your phone (QR code).

mod cookie_parts;
mod cookies;
mod json_viewer;
mod phone_url;
mod qr_code;
mod qr_matrix;
pub(super) mod script_switches;
pub(super) mod user_agent;
mod user_agent_list;

use std::rc::Rc;

use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::{DialogClose, DialogFooter};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser_engine::BrowserEngine;

/// Drops per-tab state when a tab closes.
pub(crate) fn forget_tab(id: u32) {
    user_agent::forget(id);
    script_switches::forget(id);
}

/// A dialog footer with one Close button.
pub(crate) fn close_footer() -> DialogFooter {
    DialogFooter::new().child(DialogClose::new().child(Button::new("tool-dialog-close").label("Close").outline()))
}

impl MiraiWindow {
    /// The page engine of a browser tab, when it has started.
    pub(crate) fn tool_engine(&self, id: u32) -> Option<Rc<BrowserEngine>> {
        self.browsers.get(&id).and_then(|browser| browser.engine.clone())
    }
}
