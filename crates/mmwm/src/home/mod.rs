//! Home: a new thread. The ASCII mark, the two-tone heading, the project and branch, and the composer, over the
//! dithered backdrop in the lower half. Home has no lists.

pub mod ascii_mark;
mod project_picker;

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;

/// The backdrop starts this far down the card.
const BACKDROP_TOP: f32 = 0.45;
const BACKDROP_OPACITY: f32 = 0.5;

impl MmwmWindow {
    pub(crate) fn render_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let composer = v_flex().w_full().max_w(look::CHAT_WIDTH).gap(px(8.)).child(self.render_project_picker(cx)).child(self.render_composer(window, cx));
        let content = v_flex()
            .relative()
            .size_full()
            .items_center()
            .pt(relative(0.18))
            .px(px(24.))
            .gap(px(20.))
            .child(self.mark.render(cx))
            .child(look::two_tone("Mirai.", "Where should it work next?", look::TEXT_HEADING, cx))
            .child(composer);
        let page = div().relative().size_full().child(home_backdrop(cx)).child(content);
        ui::motion::page_enter(page, "mmwm-page-home")
    }
}

/// The empty-chat picture in the lower half, its top fading into the card.
fn home_backdrop(cx: &App) -> impl IntoElement + use<> {
    let card = look::card_bg(cx);
    let fade = linear_gradient(180., linear_color_stop(card, 0.), linear_color_stop(card.opacity(0.), 1.));
    div()
        .absolute()
        .left_0()
        .bottom_0()
        .w_full()
        .h(relative(1. - BACKDROP_TOP))
        .child(div().relative().size_full().opacity(BACKDROP_OPACITY).child(chat_transcript::empty_chat_backdrop::empty_chat_backdrop(cx)))
        .child(div().absolute().top_0().left_0().w_full().h(relative(0.6)).bg(fade))
}
