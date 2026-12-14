//! The context ring in the composer row: a real arc, and a card with the numbers and a Compact action.

use std::f32::consts::PI;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};

const RING_SIZE: f32 = 18.;
const STROKE: f32 = 2.;
const ARC_SEGMENTS: usize = 48;

pub(crate) fn percent_used(used: u64, window: u64) -> f32 {
    used as f32 / window.max(1) as f32 * 100.
}

fn progress_color(percent: f32, theme: &Theme) -> Hsla {
    if percent > 90. {
        rgb(0xf0716b).into()
    } else if percent > 70. {
        rgb(0xf2b33d).into()
    } else {
        theme.primary
    }
}

fn arc_points(center: Point<Pixels>, radius: f32, fraction: f32) -> Vec<Point<Pixels>> {
    let start = -PI / 2.;
    (0..=ARC_SEGMENTS)
        .map(|step| {
            let angle = start + fraction * 2. * PI * step as f32 / ARC_SEGMENTS as f32;
            point(center.x + px(radius * angle.cos()), center.y + px(radius * angle.sin()))
        })
        .collect()
}

fn paint_arc(window: &mut Window, points: &[Point<Pixels>], closed: bool, color: Hsla) {
    let mut builder = PathBuilder::stroke(px(STROKE));
    builder.add_polygon(points, closed);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn ring_canvas(percent: f32, track: Hsla, progress: Hsla) -> impl IntoElement {
    let fraction = (percent / 100.).clamp(0.01, 1.);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = RING_SIZE / 2. - STROKE / 2.;
            paint_arc(window, &arc_points(center, radius, 1.), true, track);
            paint_arc(window, &arc_points(center, radius, fraction), false, progress);
        },
    )
    .size(px(RING_SIZE))
}

/// The ring button; clicking it opens the details card.
pub(crate) fn context_ring(hub: HubHandle, thread_id: String, used: u64, window_tokens: u64, can_compact: bool, theme: &Theme) -> Popover {
    let percent = percent_used(used, window_tokens);
    let trigger = Button::new("context-ring-trigger").ghost().with_size(Size::Size(px(28.))).rounded(px(3.)).child(div().size(px(28.)).flex().items_center().justify_center().child(ring_canvas(percent, theme.muted_foreground.opacity(0.3), progress_color(percent, theme))));
    Popover::new("context-ring-card").anchor(Anchor::BottomRight).trigger(trigger).content(move |_, window, cx| {
        let hub = hub.clone();
        let thread_id = thread_id.clone();
        window.use_keyed_state("context-ring-card-state", cx, move |_, _| RingCard { hub, thread_id, used, window_tokens, can_compact })
    })
}

struct RingCard {
    hub: HubHandle,
    thread_id: String,
    used: u64,
    window_tokens: u64,
    can_compact: bool,
}

fn thousands(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f32 / 1_000_000.)
    } else if tokens >= 1_000 {
        format!("{}k", tokens / 1_000)
    } else {
        tokens.to_string()
    }
}

impl Render for RingCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let percent = percent_used(self.used, self.window_tokens);
        let hub = self.hub.clone();
        let thread_id = self.thread_id.clone();
        v_flex()
            .p_3()
            .gap_2()
            .min_w(px(200.))
            .child(div().text_sm().text_color(theme.foreground).child(format!("{} / {} tokens", thousands(self.used), thousands(self.window_tokens))))
            .child(div().text_xs().text_color(theme.muted_foreground).child(format!("{percent:.0}% of the context window used")))
            .children(self.can_compact.then(|| h_flex().child(Button::new("context-compact").ghost().label("Compact").on_click(move |_, _, _| hub.send(HubCall::CompactThread { thread_id: thread_id.clone() })))))
    }
}
