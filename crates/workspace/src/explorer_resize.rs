//! Explorer ⋯ → Reset panel width. The file tree lives in the side bar now, so this puts the side bar back
//! at its default width (the side bar's edge is the one to drag).

use gpui_kit::*;

use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn reset_tree_width(&mut self, cx: &mut Context<Self>) {
        self.sidebar_width = 0.;
        self.save_layout_now();
        cx.notify();
    }
}
