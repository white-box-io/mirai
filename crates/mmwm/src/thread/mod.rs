//! A thread: the timeline in a reading column, a "Latest" button when you scrolled up, the composer below.

mod question;
pub mod rows;
pub mod timeline;

use agent::thread::ChatItem;
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;
use question::{Trailing, trailing_of};
use rows::{RowContext, change_for_tool, render_item};

/// What one list row shows, copied out of the hub.
enum RowData {
    Item(usize, ChatItem, RowContext),
    Trailing(Trailing),
    Gone,
}

impl MmwmWindow {
    pub(crate) fn render_thread_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = list(self.timeline.state.clone(), cx.processor(|this: &mut Self, row: usize, _, cx| this.render_timeline_row(row, cx))).size_full();
        let latest = (!self.timeline.is_following()).then(|| {
            div().absolute().bottom_2().right_4().child(Button::new("mmwm-latest").icon(ui::mirai_icon("arrow-down")).label("Latest").on_click(cx.listener(|this, _, _, cx| {
                this.timeline.follow_latest();
                cx.notify();
            })))
        });
        let timeline = div().relative().flex_1().min_h_0().w_full().child(list).vertical_scrollbar(&self.timeline.state).children(latest);
        let composer = h_flex().w_full().justify_center().px(px(24.)).pb(px(12.)).child(div().w_full().max_w(look::CHAT_WIDTH + px(40.)).child(self.render_composer(window, cx)));
        v_flex().size_full().child(timeline).child(composer)
    }

    fn row_data(&self, row: usize) -> RowData {
        let hub = self.hub.read();
        let Some(thread) = self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)) else { return RowData::Gone };
        match thread.items.get(row) {
            Some(item) => {
                let edit = match item {
                    ChatItem::Tool { kind, title, details, .. } if matches!(kind.as_str(), "edit" | "delete" | "move") => change_for_tool(&thread.changes, details, title).cloned(),
                    _ => None,
                };
                let context = RowContext {
                    thread_id: thread.id.clone(),
                    sent_label: thread.sent_label(row),
                    asking_tool: thread.pending_permission.as_ref().and_then(|request| request.tool_call_id.clone()),
                    edit,
                };
                RowData::Item(row, item.clone(), context)
            }
            None if row == thread.items.len() => RowData::Trailing(trailing_of(thread)),
            None => RowData::Gone,
        }
    }

    fn render_timeline_row(&mut self, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let thread_id = self.page().thread_id().unwrap_or_default().to_string();
        let content = match self.row_data(row) {
            RowData::Item(index, item, context) => render_item(index, &item, &context, cx),
            RowData::Trailing(trailing) => self.render_trailing(&thread_id, trailing, cx),
            RowData::Gone => div().into_any_element(),
        };
        // A list row takes the list's width, so the reading column is centred inside a full-width row.
        h_flex().w_full().justify_center().child(div().w_full().max_w(look::CHAT_WIDTH + px(48.)).px(px(24.)).pt(if row == 0 { px(20.) } else { px(0.) }).child(content)).into_any_element()
    }
}
