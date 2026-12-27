//! Messages sent while a thread runs wait here, above the message box: some go in at the agent's next step, the
//! others when the turn ends. Send now puts one in at once.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use ui::kit::shell::icon_button::small_icon_button;
use ui::kit::tokens;

/// Puts a queued message back into the message box.
pub type EditFollowUp = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// One waiting message, and whether it waits for the end of the turn.
#[derive(Clone, Debug, PartialEq)]
pub struct FollowUp {
    pub text: String,
    pub after_turn: bool,
}

const MAX_ROWS_SHOWN: usize = 5;

pub fn render_follow_ups(id_prefix: &'static str, thread_id: &str, follow_ups: &[FollowUp], running: bool, hub: &HubHandle, on_edit: EditFollowUp, cx: &App) -> Option<AnyElement> {
    if follow_ups.is_empty() {
        return None;
    }
    let palette = theme::palette(cx);
    let mut list = v_flex()
        .w_full()
        .px(px(10.))
        .py(px(4.))
        .gap(px(2.))
        .rounded(tokens::radius_2xl())
        .border_1()
        .border_color(palette.line)
        .bg(palette.raised);
    for (index, follow_up) in follow_ups.iter().enumerate().take(MAX_ROWS_SHOWN) {
        list = list.child(follow_up_row(id_prefix, thread_id, index, follow_up, running, hub, on_edit.clone(), cx));
    }
    if follow_ups.len() > MAX_ROWS_SHOWN {
        list = list.child(div().text_size(tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(format!("{} more", follow_ups.len() - MAX_ROWS_SHOWN)));
    }
    Some(list.into_any_element())
}

fn follow_up_row(id_prefix: &'static str, thread_id: &str, index: usize, follow_up: &FollowUp, running: bool, hub: &HubHandle, on_edit: EditFollowUp, cx: &App) -> impl IntoElement {
    let palette = theme::palette(cx);
    let text = follow_up.text.as_str();
    let (icon, when) = match (running, follow_up.after_turn) {
        (false, _) => ("clock", "waiting"),
        (true, false) => ("message", "goes in at the next step"),
        (true, true) => ("queue", "after this turn"),
    };
    let send_now = {
        let (hub, thread_id) = (hub.clone(), thread_id.to_string());
        Button::new(SharedString::from(format!("{id_prefix}-follow-up-now-{index}")))
            .ghost()
            .xsmall()
            .h(px(26.))
            .icon(ui::mirai_icon("arrow-up"))
            .label("Send now")
            .on_click(move |_, _, _| hub.send(HubCall::FollowUpSendNow { thread_id: thread_id.clone(), index: Some(index) }))
    };
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let edit = {
        let hub = hub.clone();
        let thread_id = thread_id.to_string();
        let text = text.to_string();
        small_icon_button(SharedString::from(format!("{id_prefix}-follow-up-edit-{index}")), "pencil", cx)
            .tooltip("Edit: back into the message box")
            .on_click(move |_, window, cx| {
                hub.send(HubCall::FollowUpTake { thread_id: thread_id.clone(), index });
                on_edit(text.clone(), window, cx);
            })
    };
    let remove = {
        let hub = hub.clone();
        let thread_id = thread_id.to_string();
        small_icon_button(SharedString::from(format!("{id_prefix}-follow-up-remove-{index}")), "close", cx)
            .tooltip("Remove")
            .on_click(move |_, _, _| hub.send(HubCall::FollowUpTake { thread_id: thread_id.clone(), index }))
    };
    h_flex()
        .gap(px(4.))
        .items_center()
        .text_size(tokens::text_ui(cx))
        .child(ui::mirai_icon(icon).xsmall().text_color(palette.text_muted))
        .child(div().flex_1().min_w_0().truncate().text_color(palette.text).child(one_line))
        .child(div().flex_none().text_size(tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(when))
        .child(send_now)
        .child(edit)
        .child(remove)
}
