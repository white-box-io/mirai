//! "Context nearly full — Compact": offered above the composer when a thread's context passes the threshold.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};

/// Shown only while the thread is idle and its context is at or past the threshold.
pub(crate) fn should_show(used: Option<u64>, window_tokens: Option<u64>, threshold_percent: u32, running: bool) -> bool {
    match (used, window_tokens) {
        (Some(used), Some(window_tokens)) if window_tokens > 0 && !running => used as f64 / window_tokens as f64 * 100.0 >= f64::from(threshold_percent),
        _ => false,
    }
}

pub(crate) fn banner(hub: HubHandle, thread_id: String, theme: &Theme, cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .w_full()
        .gap_2()
        .px(px(10.))
        .py(px(6.))
        .items_center()
        .rounded(ui::kit::tokens::radius_xl())
        .border_1()
        .border_color(theme.border)
        .bg(::theme::palette(cx).recess)
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(ui::mirai_icon("info"))
        .child(div().flex_1().min_w_0().truncate().child("Context nearly full"))
        .child(Button::new("compact-banner-button").primary().small().label("Compact").on_click(move |_, _, _| hub.send(HubCall::CompactThread { thread_id: thread_id.clone() })))
}

#[cfg(test)]
mod tests {
    use super::should_show;

    #[test]
    fn shows_at_the_threshold_when_idle() {
        assert!(should_show(Some(80), Some(100), 80, false));
        assert!(!should_show(Some(79), Some(100), 80, false));
    }

    #[test]
    fn hidden_while_running_or_without_numbers() {
        assert!(!should_show(Some(95), Some(100), 80, true));
        assert!(!should_show(None, Some(100), 80, false));
        assert!(!should_show(Some(5), Some(0), 80, false));
    }
}
