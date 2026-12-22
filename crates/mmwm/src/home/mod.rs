//! Home: a new chat. ASCII mark, the two-tone heading, the project and branch picker and the composer,
//! over the dithered backdrop (lower half only, fading to the card colour at the top). Home has no lists.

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
        let heading = div()
            .flex()
            .text_size(px(24.))
            .child(div().text_color(look::muted(cx)).child("Mirai."))
            .child(div().text_color(look::ink(cx)).child("\u{a0}Where should it work next?"));
        let content = v_flex()
            .relative()
            .size_full()
            .items_center()
            .pt(relative(0.2))
            .px(px(24.))
            .gap(px(14.))
            .child(self.mark.render(cx))
            .child(heading)
            .child(v_flex().w_full().max_w(look::HOME_COMPOSER_WIDTH).gap(px(8.)).child(self.render_project_picker(cx)).child(self.render_composer(window, cx)));
        div().relative().size_full().child(home_backdrop(cx)).child(content)
    }
}

/// The empty-chat picture in the lower half, its top fading into the card.
fn home_backdrop(cx: &App) -> impl IntoElement + use<> {
    let card = look::card_bg(cx);
    div()
        .absolute()
        .left_0()
        .bottom_0()
        .w_full()
        .h(relative(1. - BACKDROP_TOP))
        .child(div().relative().size_full().opacity(BACKDROP_OPACITY).child(chat_transcript::empty_chat_backdrop::empty_chat_backdrop(cx)))
        .child(div().absolute().top_0().left_0().w_full().h(relative(0.6)).bg(linear_gradient(180., linear_color_stop(card, 0.), linear_color_stop(card.opacity(0.), 1.))))
}
