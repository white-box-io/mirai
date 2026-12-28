//! The context indicator in the composer row: usage text over a 2 px bar, and a card with the numbers and a Compact action.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};

const BAR_WIDTH: f32 = 28.;
const BAR_HEIGHT: f32 = 2.;

pub(crate) fn percent_used(used: u64, window: u64) -> f32 {
    used as f32 / window.max(1) as f32 * 100.
}

fn progress_color(percent: f32, theme: &Theme) -> Hsla {
    if percent >= 90. {
        theme.danger
    } else if percent >= 70. {
        theme.warning
    } else {
        theme.muted_foreground
    }
}

fn indicator(used: u64, window_tokens: u64, theme: &Theme) -> impl IntoElement {
    let percent = percent_used(used, window_tokens);
    let fraction = (percent / 100.).clamp(0., 1.);
    let track = ui::synara::hairline(theme);
    v_flex()
        .items_end()
        .gap(px(3.))
        .child(div().font_family(theme.mono_font_family.clone()).text_xs().text_color(theme.muted_foreground).child(thousands(used)))
        .child(div().w(px(BAR_WIDTH)).h(px(BAR_HEIGHT)).bg(track).child(div().w(px(BAR_WIDTH * fraction)).h(px(BAR_HEIGHT)).bg(progress_color(percent, theme))))
}

/// The indicator button; clicking it opens the details card.
pub(crate) fn context_ring(hub: HubHandle, thread_id: String, used: u64, window_tokens: u64, can_compact: bool, theme: &Theme) -> Popover {
    let trigger = Button::new("context-ring-trigger").ghost().rounded(ui::kit::tokens::radius_md()).child(indicator(used, window_tokens, theme));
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
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.foreground).child(format!("{} / {} tokens", thousands(self.used), thousands(self.window_tokens))))
            .child(div().text_xs().text_color(::theme::palette(cx).text_soft).child(format!("{percent:.0}% of the context window used")))
            .children(self.can_compact.then(|| h_flex().child(Button::new("context-compact").outline().label("Compact").h(px(28.)).on_click(move |_, _, _| hub.send(HubCall::CompactThread { thread_id: thread_id.clone() })))))
    }
}
