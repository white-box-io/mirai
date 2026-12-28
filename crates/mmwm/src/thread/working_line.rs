//! Over the composer while a turn runs: the moving mark, what the agent is on, and for how long. It is drawn with
//! the frame, so its seconds never draw the chat again.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use super::row_data::duration_label;
use crate::MmwmWindow;
use crate::look;

impl MmwmWindow {
    pub(crate) fn render_working_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let working = self.shown.composer.working.as_ref()?;
        let line = h_flex()
            .h(px(36.))
            .items_center()
            // The same loader as the main window's chat, in the style picked in Settings.
            .child(div().w(look::GUTTER_WIDTH).flex_none().child(ui::working_loader(agent::store::working_animation(), look::ink(cx))))
            .child(div().flex_1().min_w_0().truncate().text_color(look::muted(cx)).child(working.label.clone()))
            .child(look::number(duration_label(working.since.elapsed().as_secs()), look::muted(cx), cx));
        Some(line.into_any_element())
    }
}
