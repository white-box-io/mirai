//! One thread in Running: its ring, the title and its age, then the agent's logo and the latest step. The state
//! is spelled out only when you can act on it. On hover pin, archive and "..." show, and after a moment its card.
//! Right-click opens the same menu as "...". Renaming and "Delete this thread?" happen in the row itself.

use gpui_kit::component::input::Input;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::row_shape;
use super::thread_actions::thread_menu;
use crate::MmwmWindow;
use crate::data::projects::ThreadRowData;
use crate::kit::{Sound, ghost_button, play, provider_logo, status_ring, unread_dot};
use crate::look;
use crate::window::regions::Region;

impl MmwmWindow {
    pub(super) fn render_thread_row(&mut self, row: &ThreadRowData, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.page().thread_id() == Some(row.id.as_str());
        let menu_open = self.sidebar.menu_for.as_deref() == Some(row.id.as_str()) || self.sidebar.context_for.as_deref() == Some(row.id.as_str());
        let hovered = self.sidebar.hovered.as_deref() == Some(row.id.as_str()) || menu_open;
        let unread = row.unread && !selected;
        let (open_id, hover_id, menu_id) = (row.id.clone(), row.id.clone(), row.id.clone());
        let right = if hovered {
            self.render_row_actions(row, cx).into_any_element()
        } else {
            h_flex().flex_none().gap(px(6.)).items_center().when(unread, |right| right.child(unread_dot(cx))).child(look::number(row.age.clone(), look::muted(cx), cx)).into_any_element()
        };
        let title = self.render_row_title(row, unread);
        let text = v_flex().flex_1().min_w_0().gap(px(2.)).child(h_flex().w_full().h(px(20.)).gap(px(8.)).items_center().child(title).child(right)).child(self.render_second_line(row, cx));
        let card = (hovered && !menu_open && self.sidebar.card_for.as_deref() == Some(row.id.as_str())).then(|| self.render_hover_card(row, cx));
        let (view, row_for_menu) = (cx.entity(), row.clone());
        row_shape(SharedString::from(format!("mmwm-thread-{}", row.id)), None, selected, cx)
            .relative()
            .py(px(6.))
            .items_start()
            .child(div().pt(px(3.)).child(status_ring(row.phase, self.frame, cx)))
            .child(text)
            .children(card)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| this.on_row_hover(&hover_id, *hovered, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| this.on_row_right_click(&menu_id, cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.sidebar.renaming.is_some() {
                    this.finish_rename(false, cx);
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::ThreadSelect);
                this.open_thread(open_id.clone(), window, cx);
            }))
            .context_menu(move |menu, _, _| thread_menu(menu, &row_for_menu, &view))
            .into_any_element()
    }

    /// The title, or a text box while the thread is renamed; a click in the box stays in the box.
    fn render_row_title(&self, row: &ThreadRowData, unread: bool) -> AnyElement {
        match self.sidebar.renaming.as_ref().filter(|renaming| renaming.thread_id == row.id) {
            Some(renaming) => div().id("mmwm-rename").flex_1().min_w_0().on_click(|_, _, cx| cx.stop_propagation()).child(Input::new(&renaming.input)).into_any_element(),
            None => div().flex_1().min_w_0().truncate().when(unread, |title| title.font_weight(FontWeight::SEMIBOLD)).child(row.title.clone()).into_any_element(),
        }
    }

    /// The agent's logo, the branch, the state word and the latest step; or the delete question.
    fn render_second_line(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> AnyElement {
        let line = h_flex().w_full().min_w_0().gap(px(6.)).items_center().text_size(look::TEXT_SMALL).text_color(look::muted(cx));
        if self.sidebar.confirm_delete.as_deref() == Some(row.id.as_str()) {
            let delete_id = row.id.clone();
            let delete = ghost_button(SharedString::from(format!("mmwm-delete-yes-{}", row.id)), "trash", "Delete", cx).text_color(look::red(cx)).on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.delete_thread(delete_id.clone(), window, cx);
            }));
            let cancel = ghost_button(SharedString::from(format!("mmwm-delete-no-{}", row.id)), "close", "Cancel", cx).on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.cancel_delete(cx);
            }));
            return line.child(div().flex_1().min_w_0().truncate().child("Delete this thread?")).child(delete).child(cancel).into_any_element();
        }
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
        line.child(provider_logo(&row.provider, px(12.), cx)).children(branch).children(word).child(div().flex_1().min_w_0().truncate().child(row.last_step.clone())).into_any_element()
    }

    /// The card waits until the mouse rests on the row, so moving down the list does not flash cards.
    fn on_row_hover(&mut self, thread_id: &str, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            self.sidebar.hovered = Some(thread_id.to_string());
            self.sidebar.card_for = None;
            // Back on a row: a right-click menu is closed by now.
            self.sidebar.context_for = None;
            self.show_card_later(thread_id.to_string(), cx);
        } else if self.sidebar.hovered.as_deref() == Some(thread_id) {
            self.sidebar.hovered = None;
            self.sidebar.card_for = None;
        }
        self.redraw(Region::Sidebar, cx);
    }

    /// The right-click menu covers the card's place, so the card goes until the mouse comes back to a row.
    fn on_row_right_click(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        self.sidebar.card_for = None;
        self.sidebar.context_for = Some(thread_id.to_string());
        self.redraw(Region::Sidebar, cx);
    }

    fn show_card_later(&self, thread_id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ui::motion::HOVER_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                let menu_open = this.sidebar.menu_for.is_some() || this.sidebar.context_for.is_some();
                if this.sidebar.hovered.as_ref() == Some(&thread_id) && !menu_open {
                    this.sidebar.card_for = Some(thread_id);
                    this.redraw(Region::Sidebar, cx);
                }
            });
        })
        .detach();
    }
}
