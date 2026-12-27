//! Messages sent while the agent works, on top of the composer: each says when it goes in, and can go now, be
//! edited (a click puts it back in the box) or be dropped.

use gpui_kit::component::h_flex;
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::shown::WaitingMessage;
use crate::kit::{Sound, icon_button, play};
use crate::look;

const ROWS_SHOWN: usize = 4;

impl MmwmWindow {
    pub(super) fn render_waiting(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let thread_id = self.page().thread_id()?.to_string();
        let waiting = &self.shown.composer.waiting;
        if waiting.is_empty() {
            return None;
        }
        let rows: Vec<AnyElement> = waiting.iter().enumerate().take(ROWS_SHOWN).map(|(index, message)| self.waiting_row(&thread_id, index, message, cx)).collect();
        let more = waiting.len().saturating_sub(ROWS_SHOWN);
        let more = (more > 0).then(|| div().px(px(10.)).pb(px(4.)).child(look::number(format!("{more} more"), look::muted(cx), cx)));
        Some(look::card(cx).w_full().flex().flex_col().p(px(4.)).children(rows).children(more).into_any_element())
    }

    fn waiting_row(&self, thread_id: &str, index: usize, message: &WaitingMessage, cx: &mut Context<Self>) -> AnyElement {
        let (icon, when) = if message.after_turn { ("queue", "after this turn") } else { ("message", "goes in at the next step") };
        let when = if self.shown.composer.running { when } else { "waiting" };
        let line = message.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let (now_id, drop_id, edit_id, text) = (thread_id.to_string(), thread_id.to_string(), thread_id.to_string(), message.text.clone());
        let send_now = crate::kit::ghost_button(("mmwm-waiting-now", index), "arrow-up", "Send now", cx).on_click(cx.listener(move |this, _, _, _| {
            play(Sound::Sent);
            this.hub.send(HubCall::FollowUpSendNow { thread_id: now_id.clone(), index: Some(index) });
        }));
        let remove = icon_button(("mmwm-waiting-drop", index), "close", "Remove", 24., cx).on_click(cx.listener(move |this, _, _, _| {
            play(Sound::Removed);
            this.hub.send(HubCall::FollowUpTake { thread_id: drop_id.clone(), index });
        }));
        let edit = div().id(("mmwm-waiting-edit", index)).flex_1().min_w_0().truncate().cursor_pointer().child(line).on_click(cx.listener(move |this, _, window, cx| {
            this.hub.send(HubCall::FollowUpTake { thread_id: edit_id.clone(), index });
            let draft = this.composer.read(cx).value().to_string();
            let joined = if draft.trim().is_empty() { text.clone() } else { format!("{text}\n\n{draft}") };
            this.composer.update(cx, |composer, cx| composer.set_value(joined, window, cx));
            this.focus_composer(window, cx);
        }));
        let row = h_flex()
            .h(px(30.))
            .w_full()
            .pl(px(10.))
            .pr(px(4.))
            .gap(px(8.))
            .items_center()
            .child(ui::mirai_icon(icon).text_color(look::muted(cx)))
            .child(edit)
            .child(look::number(when, look::muted(cx), cx))
            .child(send_now)
            .child(remove);
        ui::motion::row_enter(row, SharedString::from(format!("mmwm-waiting-{thread_id}-{index}")))
    }
}
