//! How full the agent's context is: tokens over a thin bar. A click shows the numbers and Compact.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::v_flex;
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::look;

const BAR_WIDTH: f32 = 32.;

/// "24k", "1.2M".
fn short_tokens(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{}k", tokens / 1_000),
        _ => format!("{:.1}M", tokens as f32 / 1_000_000.),
    }
}

/// 0 to 1.
fn fill(used: u64, window: u64) -> f32 {
    (used as f32 / window.max(1) as f32).clamp(0., 1.)
}

fn bar_color(filled: f32, cx: &App) -> Hsla {
    match filled {
        0.9.. => look::red(cx),
        0.7.. => look::amber(cx),
        _ => look::muted(cx),
    }
}

impl MmwmWindow {
    pub(super) fn render_context_meter(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let thread_id = self.page().thread_id()?.to_string();
        let (used, window_tokens) = self.shown.composer.context?;
        let filled = fill(used, window_tokens);
        let bar = div().w(px(BAR_WIDTH)).h(px(2.)).bg(look::selected_fill(cx)).child(div().h_full().w(px(BAR_WIDTH * filled)).bg(bar_color(filled, cx)));
        let content = v_flex().items_end().gap(px(3.)).child(look::number(short_tokens(used), look::muted(cx), cx).line_height(px(11.))).child(bar);
        let label = format!("{} of {} tokens, {:.0}% full", short_tokens(used), short_tokens(window_tokens), filled * 100.);
        let (hub, can_compact) = (self.hub.clone(), self.shown.composer.can_compact);
        let meter = Button::new("mmwm-context").ghost().h(ui::kit::composer::CONTROL).px(px(8.)).child(content).dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
            let menu = menu.label(label.clone());
            let (hub, thread_id) = (hub.clone(), thread_id.clone());
            let compact = can_compact.then(|| {
                PopupMenuItem::new("Compact the chat").on_click(move |_, _, _| {
                    play(Sound::Confirm);
                    hub.send(HubCall::CompactThread { thread_id: thread_id.clone() });
                })
            });
            ui::picker_menu(match compact {
                Some(compact) => menu.item(compact),
                None => menu,
            })
        });
        Some(meter.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{fill, short_tokens};

    #[::core::prelude::v1::test]
    fn tokens_read_short() {
        assert_eq!(short_tokens(900), "900");
        assert_eq!(short_tokens(24_300), "24k");
        assert_eq!(short_tokens(1_200_000), "1.2M");
        assert_eq!(fill(500, 0), 1.);
    }
}
