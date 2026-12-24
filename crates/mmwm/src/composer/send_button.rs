//! Send and Stop, a matching pair: the same 32 px disc with one flat fill and a small mark, no ring, glow or
//! gradient. Empty box: a quiet disc. With a message: an ink disc with an arrow. While the agent works and the box
//! is empty: an ink disc with a small square. Typing for a working agent shows a quiet Stop beside Send.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::h_flex;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;

const SIZE: Pixels = px(32.);
const ARROW: Pixels = px(16.);
/// The stop mark: a square with softly rounded corners.
const SQUARE: Pixels = px(10.);

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Empty,
    Ready,
    Stop,
}

fn disc(id: &'static str, tip: &'static str, fill: Hsla) -> Stateful<Div> {
    h_flex()
        .id(id)
        .size(SIZE)
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill)
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
}

/// The ink disc both Send and Stop use; it dims a little under the mouse.
fn ink_disc(id: &'static str, tip: &'static str, cx: &App) -> Stateful<Div> {
    disc(id, tip, look::ink(cx)).cursor_pointer().hover(|style| style.opacity(0.85)).active(|style| style.opacity(0.7))
}

fn arrow(color: Hsla) -> impl IntoElement {
    ui::mirai_icon("arrow-up").size(ARROW).text_color(color)
}

fn square(color: Hsla) -> impl IntoElement {
    div().size(SQUARE).rounded(px(2.)).bg(color)
}

fn quiet_disc(cx: &App) -> Stateful<Div> {
    disc("mmwm-send-empty", "Write a message first", look::selected_fill(cx)).child(arrow(look::muted(cx)))
}

fn ready_disc(cx: &App) -> Stateful<Div> {
    ink_disc("mmwm-send", "Send  Enter", cx).child(arrow(cx.theme().background))
}

fn stop_disc(cx: &App) -> Stateful<Div> {
    ink_disc("mmwm-stop", "Stop  Esc", cx).child(square(cx.theme().background))
}

/// Stop beside Send, while a message is typed for a working agent: the quiet disc, so Send stays the one ink button.
fn small_stop(cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    disc("mmwm-stop-small", "Stop the agent  Esc", look::selected_fill(cx)).cursor_pointer().hover(move |style| style.bg(hover)).child(square(look::ink(cx)))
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
            Face::Empty => quiet_disc(cx).into_any_element(),
            Face::Stop => stop_disc(cx).on_click(stop).into_any_element(),
            Face::Ready => {
                let send = ready_disc(cx).on_click(cx.listener(|this, _, window, cx| this.send_from_composer(false, window, cx)));
                h_flex().gap(px(6.)).items_center().children(running.then(|| small_stop(cx).on_click(stop))).child(send).into_any_element()
            }
        }
    }
}
