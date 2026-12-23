//! The right panel beside a thread: Details and Review tabs (and a plus with more places to look).

mod details_tab;
mod diff_lines;
mod review_state;
mod review_tab;

pub(crate) use review_state::ReviewState;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;
use crate::window::RightTab;

fn tab(id: &'static str, icon: &'static str, label: &'static str, active: bool, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    h_flex()
        .id(id)
        .h(px(26.))
        .px(px(8.))
        .gap(px(6.))
        .items_center()
        .cursor_pointer()
        .text_size(px(12.5))
        .when(active, |tab| tab.bg(look::selected_fill(cx)).text_color(look::ink(cx)))
        .when(!active, move |tab| tab.text_color(look::muted(cx)).hover(move |style| style.bg(hover)))
        .child(ui::mirai_icon(icon).size(px(13.)))
        .child(label)
}

impl MmwmWindow {
    pub(crate) fn render_right_panel(&mut self, thread_id: &str, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let more = Button::new("mmwm-panel-more").ghost().w(px(24.)).h(px(24.)).icon(ui::mirai_icon("plus").size(px(13.))).dropdown_menu(move |menu, _, _| {
            let view = view.clone();
            ui::picker_menu(menu.item(PopupMenuItem::new("Open IDE").on_click(move |_, _, cx| view.update(cx, |this, cx| this.open_ide(cx)))))
        });
        let tabs = h_flex()
            .h(px(40.))
            .flex_none()
            .px(px(10.))
            .gap(px(4.))
            .items_center()
            .border_b_1()
            .border_color(look::hairline(cx))
            .child(tab("mmwm-tab-details", "file-text", "Details", self.right_tab == RightTab::Details, cx).on_click(cx.listener(|this, _, _, cx| {
                this.right_tab = RightTab::Details;
                cx.notify();
            })))
            .child(tab("mmwm-tab-review", "diff", "Review", self.right_tab == RightTab::Review, cx).on_click(cx.listener(|this, _, _, cx| {
                this.right_tab = RightTab::Review;
                cx.notify();
            })))
            .child(more);
        let body = match self.right_tab {
            RightTab::Details => self.render_details_tab(thread_id, window, cx).into_any_element(),
            RightTab::Review => self.render_review_tab(thread_id, window, cx).into_any_element(),
        };
        v_flex().size_full().child(tabs).child(div().flex_1().min_h_0().child(body))
    }
}
