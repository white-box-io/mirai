//! One thread in Running: its ring, the title and its age, then the agent's logo and the latest step. The state
//! is spelled out only when you can act on it. On hover pin and archive show, and after a moment its card.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::row_shape;
use crate::MmwmWindow;
use crate::data::projects::ThreadRowData;
use crate::kit::{Sound, play, provider_logo, status_ring, unread_dot};
use crate::look;
use crate::window::regions::Region;

impl MmwmWindow {
    pub(super) fn render_thread_row(&mut self, row: &ThreadRowData, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.page().thread_id() == Some(row.id.as_str());
        let hovered = self.sidebar.hovered.as_deref() == Some(row.id.as_str());
        let unread = row.unread && !selected;
        let (open_id, hover_id) = (row.id.clone(), row.id.clone());
        let right = if hovered {
            self.render_row_actions(row, cx).into_any_element()
        } else {
            h_flex().flex_none().gap(px(6.)).items_center().when(unread, |right| right.child(unread_dot(cx))).child(look::number(row.age.clone(), look::muted(cx), cx)).into_any_element()
        };
        let title = div().flex_1().min_w_0().truncate().when(unread, |title| title.font_weight(FontWeight::SEMIBOLD)).child(row.title.clone());
        let word = row.phase.needs_a_word().then(|| div().flex_none().text_color(look::phase_color(row.phase, cx)).child(row.phase.label()));
        let branch = row.worktree.clone().map(|branch| {
            h_flex()
                .flex_none()
                .max_w(px(96.))
                .gap(px(3.))
                .items_center()
                .child(ui::mirai_icon("branch").size(px(11.)).text_color(look::muted(cx)))
                .child(look::number(branch, look::muted(cx), cx).min_w_0().flex_shrink(1.).truncate())
        });
        let second_line = h_flex()
            .w_full()
            .min_w_0()
            .gap(px(6.))
            .items_center()
            .text_size(look::TEXT_SMALL)
            .text_color(look::muted(cx))
            .child(provider_logo(&row.provider, px(12.), cx))
            .children(branch)
            .children(word)
            .child(div().flex_1().min_w_0().truncate().child(row.last_step.clone()));
        let text = v_flex().flex_1().min_w_0().gap(px(2.)).child(h_flex().w_full().h(px(20.)).gap(px(8.)).items_center().child(title).child(right)).child(second_line);
        let card = (hovered && self.sidebar.card_for.as_deref() == Some(row.id.as_str())).then(|| self.render_hover_card(row, cx));
        row_shape(SharedString::from(format!("mmwm-thread-{}", row.id)), None, selected, cx)
            .relative()
            .py(px(6.))
            .items_start()
            .child(div().pt(px(3.)).child(status_ring(row.phase, self.frame, cx)))
            .child(text)
            .children(card)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| this.on_row_hover(&hover_id, *hovered, cx)))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::ThreadSelect);
                this.open_thread(open_id.clone(), window, cx);
            }))
            .into_any_element()
    }

    /// The card waits until the mouse rests on the row, so moving down the list does not flash cards.
    fn on_row_hover(&mut self, thread_id: &str, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            self.sidebar.hovered = Some(thread_id.to_string());
            self.sidebar.card_for = None;
            self.show_card_later(thread_id.to_string(), cx);
        } else if self.sidebar.hovered.as_deref() == Some(thread_id) {
            self.sidebar.hovered = None;
            self.sidebar.card_for = None;
        }
        self.redraw(Region::Sidebar, cx);
    }

    fn show_card_later(&self, thread_id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ui::motion::HOVER_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if this.sidebar.hovered.as_ref() == Some(&thread_id) {
                    this.sidebar.card_for = Some(thread_id);
                    this.redraw(Region::Sidebar, cx);
                }
            });
        })
        .detach();
    }
}
