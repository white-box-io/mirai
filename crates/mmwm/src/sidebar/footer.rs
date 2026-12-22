//! The sidebar's last row: Settings (opens them in the main window) and how many agents run now.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;

impl MmwmWindow {
    pub(super) fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let running = self.snapshot.running_agents;
        let label = if running == 1 { "1 agent running".to_string() } else { format!("{running} agents running") };
        let hover = look::hover_fill(cx);
        let settings = h_flex()
            .id("mmwm-settings")
            .h(px(30.))
            .px(px(10.))
            .gap(px(10.))
            .items_center()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(ui::mirai_icon("settings").size(px(15.)).text_color(look::ink(cx)))
            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child("Settings"))
            .on_click(cx.listener(|_, _, _, cx| cx.defer(crate::open_settings)));
        h_flex().pt(px(8.)).items_center().child(settings).child(div().flex_1()).child(look::mono_text(label, 10.5, look::muted(cx), cx).pr(px(10.)))
    }
}
