//! A thread's page: the chat in a reading column with the times in a gutter, the spine of ticks on the left edge
//! and "Latest" when you scrolled up. The composer and the working line are drawn by the window (`window::render`).

mod answers;
mod foot;
mod question;
pub mod restore;
mod restore_dialog;
mod row_data;
mod rows;
mod spine;
mod steps;
pub mod timeline;
mod working_line;

pub(crate) use rows::markdown;

use gpui_kit::component::h_flex;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::kit::ghost_button;
use crate::look;
use crate::window::regions::Region;
use row_data::RowData;

/// Rows at the end that rise into place as the reply grows.
const RISING_ROWS: usize = 2;

/// A chat row: the time in the gutter, the content beside it.
fn gutter_row(time: Option<String>, content: impl IntoElement, cx: &App) -> Div {
    let time = div().w(look::GUTTER_WIDTH).flex_none().pt(px(4.)).children(time.map(|time| look::number(time, look::muted(cx), cx)));
    h_flex().w_full().items_start().child(time).child(div().flex_1().min_w_0().child(content))
}

impl MmwmWindow {
    pub(crate) fn render_thread_page(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = list(self.timeline.state.clone(), cx.processor(|this: &mut Self, row: usize, _, cx| this.render_timeline_row(row, cx))).size_full();
        let latest = (!self.timeline.is_following()).then(|| {
            let button = ghost_button("mmwm-latest", "arrow-down", "Latest", cx).bg(look::card_bg(cx)).border_1().border_color(look::box_edge(cx)).on_click(cx.listener(|this, _, _, cx| {
                this.timeline.follow_latest();
                this.redraw(Region::Page, cx);
            }));
            div().absolute().bottom_2().w_full().flex().justify_center().child(ui::motion::pop_enter(button, "mmwm-latest-in"))
        });
        div().relative().size_full().child(list).vertical_scrollbar(&self.timeline.state).children(self.render_spine(cx)).children(latest)
    }

    fn render_timeline_row(&mut self, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let thread_id = self.page().thread_id().unwrap_or_default().to_string();
        let data = {
            let hub = self.hub.read();
            row_data::read_row(&hub, &thread_id, &self.timeline.blocks, row)
        };
        let content = self.render_row_data(&thread_id, row, data, cx);
        let rises = row + RISING_ROWS > self.timeline.blocks.len();
        let content = if rises { ui::motion::row_enter(div().w_full().child(content), SharedString::from(format!("mmwm-row-{thread_id}-{row}"))) } else { content };
        // A list row takes the list's width, so the reading column is centred inside a full-width row.
        let column = div().w_full().max_w(look::CHAT_WIDTH).pt(if row == 0 { px(20.) } else { px(0.) }).child(content);
        h_flex().w_full().justify_center().px(px(24.)).child(column).into_any_element()
    }

    fn render_row_data(&self, thread_id: &str, row: usize, data: RowData, cx: &mut Context<Self>) -> AnyElement {
        match data {
            RowData::Prompt(prompt) => rows::prompt_row(&prompt, cx).into_any_element(),
            RowData::Answer { index, text, foot } => {
                let body = rows::reading_text(thread_id, index, &text, cx);
                let foot = self.render_foot(thread_id, row, index, text, foot, cx);
                gutter_row(None, div().child(body).child(foot), cx).into_any_element()
            }
            RowData::Steps(group) => gutter_row(None, self.render_group(thread_id, row, group, cx), cx).into_any_element(),
            RowData::Item { index, item } => gutter_row(None, rows::plain_item(thread_id, index, &item, cx), cx).into_any_element(),
            RowData::Notes(notes) => gutter_row(None, div().children(notes.iter().map(|note| rows::note_line(note, cx))), cx).into_any_element(),
            RowData::End { asks, waiting_for } => {
                let asks = asks.map(|asks| self.render_question(thread_id, asks, waiting_for, cx));
                let went_back = self.render_went_back(thread_id, cx);
                gutter_row(None, div().pb(px(20.)).children(went_back).children(asks), cx).into_any_element()
            }
            RowData::Gone => div().into_any_element(),
        }
    }
}
