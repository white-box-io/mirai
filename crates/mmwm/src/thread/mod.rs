//! A thread: the timeline in a reading column, a "Latest" button when you scrolled up, the composer below.

mod question;
pub mod rows;
mod steps;
pub mod timeline;
mod turn_summary;

use agent::thread::ChatItem;
use chat_transcript::step_groups::{Block, summary};
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::look;
use question::{Trailing, trailing_of};
use rows::{RowContext, note_line, plain_item};
use steps::{GroupData, duration_label, step_of};
use turn_summary::{TurnSummary, turn_summary_of};

/// What one list row shows, copied out of the hub.
enum RowData {
    Item { index: usize, item: ChatItem, context: RowContext, answer: bool },
    Group(GroupData),
    Notes(Vec<String>),
    Trailing(TurnSummary, Trailing),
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
        let running = timeline::is_running(thread);
        let blocks = &self.timeline.blocks;
        match blocks.get(row) {
            Some(Block::Item(index)) => {
                let Some(item) = thread.items.get(*index) else { return RowData::Gone };
                let is_last_block = row + 1 == blocks.len();
                let answer = matches!(item, ChatItem::Agent(_)) && !(running && is_last_block);
                let context = RowContext { thread_id: thread.id.clone(), sent_label: thread.sent_label(*index) };
                RowData::Item { index: *index, item: item.clone(), context, answer }
            }
            Some(Block::Steps { key, items, tool_count }) => {
                // The last group belongs to the turn running now, or to the one that just ended.
                let last_group = !blocks[row + 1..].iter().any(|block| matches!(block, Block::Steps { .. }));
                let group_running = running && last_group;
                let took = match (last_group, group_running) {
                    (true, true) => thread.turn_started.map(|started| duration_label(started.elapsed().as_secs())),
                    (true, false) => thread.last_turn.map(|took| duration_label(took.as_secs())),
                    _ => None,
                };
                let steps = items.iter().filter_map(|&index| thread.items.get(index).and_then(|item| step_of(item, index, &thread.changes))).collect();
                RowData::Group(GroupData { key: *key, steps, summary: summary(&thread.items, items, *tool_count, group_running), running: group_running, took })
            }
            Some(Block::Notes(indices)) => RowData::Notes(
                indices
                    .iter()
                    .filter_map(|&index| match thread.items.get(index) {
                        Some(ChatItem::Note(text)) => Some(text.clone()),
                        _ => None,
                    })
                    .collect(),
            ),
            None if row == blocks.len() => RowData::Trailing(turn_summary_of(thread), trailing_of(thread)),
            None => RowData::Gone,
        }
    }

    fn render_timeline_row(&mut self, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let thread_id = self.page().thread_id().unwrap_or_default().to_string();
        let content = match self.row_data(row) {
            RowData::Item { index, item, context, answer } => {
                let body = plain_item(index, &item, &context, cx);
                match (answer, &item) {
                    (true, ChatItem::Agent(text)) => v_flex().child(body).child(self.answer_actions(&thread_id, index, text.clone(), cx)).into_any_element(),
                    _ => body,
                }
            }
            RowData::Group(group) => self.render_group(row, group, cx),
            RowData::Notes(notes) => v_flex().children(notes.iter().map(|note| note_line(note, cx))).into_any_element(),
            RowData::Trailing(summary, trailing) => v_flex().child(self.render_turn_summary(summary, cx)).child(self.render_trailing(&thread_id, trailing, cx)).into_any_element(),
            RowData::Gone => div().into_any_element(),
        };
        // New rows at the end rise into place as the reply grows; older rows stay still.
        let content = if row + 2 >= self.timeline.blocks.len() + 1 { ui::motion::row_enter(div().w_full().child(content), SharedString::from(format!("mmwm-row-{thread_id}-{row}"))) } else { content };
        // A list row takes the list's width, so the reading column is centred inside a full-width row.
        h_flex().w_full().justify_center().child(div().w_full().max_w(look::CHAT_WIDTH + px(48.)).px(px(24.)).pt(if row == 0 { px(20.) } else { px(0.) }).child(content)).into_any_element()
    }

    /// Under an answer: Copy, and Branch (a new thread holding the chat up to here).
    fn answer_actions(&self, thread_id: &str, index: usize, text: String, cx: &mut Context<Self>) -> Div {
        let (hub, branch_thread) = (self.hub.clone(), thread_id.to_string());
        h_flex()
            .gap(px(2.))
            .pb(px(10.))
            .child(
                look::icon_button(SharedString::from(format!("mmwm-copy-{index}")), "copy", 24., cx)
                    .tooltip(|window, cx| Tooltip::new("Copy").build(window, cx))
                    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))),
            )
            .child(
                look::icon_button(SharedString::from(format!("mmwm-branch-{index}")), "branch", 24., cx)
                    .tooltip(|window, cx| Tooltip::new("Branch from here").build(window, cx))
                    .on_click(move |_, _, _| hub.send(HubCall::ThreadBranch { thread_id: branch_thread.clone(), upto_item: index })),
            )
    }
}
