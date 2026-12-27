//! Send and Stop, the message box's round button. Empty box: quieter Send. While the agent works and the box is
//! empty it is Stop. Typing for a working agent shows a quiet Stop beside Send.

use gpui_kit::component::h_flex;
use gpui_kit::*;
use ui::kit::composer::send_button;
use ui::kit::shell::icon_button::icon_button;

use crate::MmwmWindow;

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Empty,
    Ready,
    Stop,
}

impl MmwmWindow {
    pub(super) fn render_send(&self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.shown.composer.running;
        let face = match (self.draft_is_empty(cx), running) {
            (false, _) => Face::Ready,
            (true, true) => Face::Stop,
            (true, false) => Face::Empty,
        };
        let stop = cx.listener(|this: &mut Self, _: &ClickEvent, _, _| {
            this.stop_shown_thread();
        });
        match face {
            Face::Empty => send_button("mmwm-send-empty", false, false, cx).tooltip("Write a message first").into_any_element(),
            Face::Stop => send_button("mmwm-stop", true, false, cx).tooltip("Stop  Esc").on_click(stop).into_any_element(),
            Face::Ready => {
                let send = send_button("mmwm-send", false, true, cx).tooltip("Send  Enter").on_click(cx.listener(|this, _, window, cx| this.send_from_composer(false, window, cx)));
                let small_stop = running.then(|| icon_button("mmwm-stop-small", "stop", false, cx).tooltip("Stop the agent  Esc").on_click(stop));
                h_flex().gap(px(6.)).items_center().children(small_stop).child(send).into_any_element()
            }
        }
    }
}
