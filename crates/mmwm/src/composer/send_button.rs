//! The round send button. Empty: a quiet disc. With a message: an ink face with a light rim, small sparkles and a
//! warm glow that pops in. While the agent works and the box is empty: Stop, with a ring in the working colour.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;

const SIZE: Pixels = px(32.);
/// (left, top, size, opacity) of each sparkle inside the disc.
const SPARKLES: [(f32, f32, f32, f32); 6] = [(4., 6., 6., 0.8), (20., 4., 4., 0.55), (22., 18., 7., 0.9), (7., 21., 4., 0.5), (15., 2., 3., 0.45), (25., 12., 3., 0.65)];

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Empty,
    Ready,
    Stop,
}

fn shadow(color: Hsla, down: f32, blur: f32, inset: bool) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.), px(down)), blur_radius: px(blur), spread_radius: px(0.), inset }
}

fn disc(id: &'static str, tip: &'static str) -> Stateful<Div> {
    h_flex()
        .id(id)
        .relative()
        .size(SIZE)
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .overflow_hidden()
        .active(|style| style.opacity(0.75))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
}

fn quiet_disc(cx: &App) -> Stateful<Div> {
    disc("mmwm-send-empty", "Write a message first").bg(look::selected_fill(cx)).child(ui::mirai_icon("arrow-up").size(px(15.)).text_color(look::muted(cx)))
}

fn ready_disc(cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (ink, paper, glow) = (theme.foreground, theme.background, theme.primary);
    let lifted = Hsla { l: (ink.l + if ink.l < 0.5 { 0.24 } else { -0.16 }).clamp(0., 1.), ..ink };
    let sparkle = move |&(left, top, size, opacity): &(f32, f32, f32, f32)| div().absolute().left(px(left)).top(px(top)).child(ui::mirai_icon("sparkle").size(px(size)).text_color(paper.opacity(opacity)));
    disc("mmwm-send", "Send  Enter")
        .cursor_pointer()
        .border_1()
        .border_color(paper.opacity(0.22))
        .bg(linear_gradient(180., linear_color_stop(lifted, 0.), linear_color_stop(ink, 1.)))
        .shadow(vec![shadow(glow.opacity(0.42), 2., 12., false), shadow(paper.opacity(0.35), 1., 0., true)])
        .hover(move |style| style.shadow(vec![shadow(glow.opacity(0.6), 4., 18., false), shadow(paper.opacity(0.35), 1., 0., true)]))
        .children(SPARKLES.iter().map(sparkle))
        .child(ui::mirai_icon("arrow-up").size(px(16.)).text_color(paper))
}

fn stop_disc(cx: &App) -> Stateful<Div> {
    let ring = look::working(cx);
    disc("mmwm-stop", "Stop  Esc")
        .cursor_pointer()
        .bg(look::ink(cx))
        .border_2()
        .border_color(ring)
        .hover(move |style| style.border_color(ring.opacity(0.6)))
        .child(div().size(px(9.)).rounded(px(2.)).bg(look::card_bg(cx)))
}

/// Stop beside Send, while a message is typed for a working agent.
fn small_stop(cx: &App) -> Stateful<Div> {
    crate::kit::icon_button("mmwm-stop-small", "stop", "Stop the agent", 30., cx).rounded_full()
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
            Face::Stop => ui::motion::pop_enter(div().child(stop_disc(cx).on_click(stop)), "mmwm-stop-in"),
            Face::Ready => {
                let send = ready_disc(cx).on_click(cx.listener(|this, _, window, cx| this.send_from_composer(false, window, cx)));
                let row = h_flex().gap(px(4.)).items_center().children(running.then(|| small_stop(cx).on_click(stop))).child(send);
                ui::motion::pop_enter(row, "mmwm-send-in")
            }
        }
    }
}
