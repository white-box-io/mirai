//! The sidebar's last row: Settings (they open in the main window) and how many agents work now.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use super::row_shape;
use crate::MmwmWindow;
use crate::kit::drive_mark;
use crate::look;

impl MmwmWindow {
    pub(super) fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let working = self.snapshot.running_agents;
        let count = (working > 0).then(|| h_flex().gap(px(6.)).items_center().child(drive_mark(self.frame, cx)).child(look::number(format!("{working} working"), look::muted(cx), cx)));
        let settings = row_shape("mmwm-settings", Some(look::NAV_ROW_HEIGHT), false, cx)
            .child(ui::mirai_icon("settings").size(px(15.)).text_color(look::muted(cx)))
            .child(div().flex_1().font_weight(FontWeight::MEDIUM).child("Settings"))
            .children(count)
            .on_click(cx.listener(|_, _, _, cx| cx.defer(crate::open_settings)));
        div().flex_none().w_full().p(px(8.)).border_t_1().border_color(look::hairline(cx)).child(settings)
    }
}
