//! The spine: one tick per block on the chat's left edge. Long ink ticks are your messages, short ones steps, the
//! middle ones answers; the last one takes the working colour while the agent works. A click goes there.

use chat_transcript::step_groups::Block;
use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::look;
use crate::window::regions::Region;

const MOST_TICKS: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tick {
    Yours,
    Steps,
    Answer,
}

/// (row, tick) for the spine; a long chat keeps only your messages, and of those the newest.
fn ticks_of(blocks: &[Block], is_yours: impl Fn(usize) -> bool) -> Vec<(usize, Tick)> {
    let tick = |(row, block): (usize, &Block)| match block {
        Block::Item(index) if is_yours(*index) => Some((row, Tick::Yours)),
        Block::Item(_) => Some((row, Tick::Answer)),
        Block::Steps { .. } => Some((row, Tick::Steps)),
        Block::Notes(_) => None,
    };
    let mut ticks: Vec<(usize, Tick)> = blocks.iter().enumerate().filter_map(tick).collect();
    if ticks.len() > MOST_TICKS {
        ticks.retain(|(_, tick)| *tick == Tick::Yours);
    }
    let extra = ticks.len().saturating_sub(MOST_TICKS);
    ticks.split_off(extra)
}

impl MmwmWindow {
    pub(super) fn render_spine(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ticks = ticks_of(&self.timeline.blocks, |index| self.timeline.prompts.contains(&index));
        if ticks.len() < 3 {
            return None;
        }
        let last = ticks.len() - 1;
        let running = self.shown.composer.running;
        let marks: Vec<Stateful<Div>> = ticks.into_iter().enumerate().map(|(position, (row, tick))| self.spine_tick(row, tick, running && position == last, cx)).collect();
        let column = v_flex().children(marks);
        Some(div().absolute().left(px(16.)).top_0().bottom_0().flex().flex_col().justify_center().child(column).into_any_element())
    }

    fn spine_tick(&self, row: usize, tick: Tick, is_now: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let (width, color) = match tick {
            Tick::Yours => (16., look::ink(cx)),
            Tick::Steps => (6., look::dim(cx)),
            Tick::Answer => (10., look::muted(cx)),
        };
        let color = if is_now { look::working(cx) } else { color };
        let group = SharedString::from(format!("mmwm-tick-{row}"));
        div()
            .id(("mmwm-spine", row))
            .group(group.clone())
            .h(px(10.))
            .w(px(24.))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(div().h(px(2.)).w(px(width)).bg(color).group_hover(group, |style| style.w(px(20.))))
            .on_click(cx.listener(move |this, _, _, cx| {
                play(Sound::Select);
                this.timeline.go_to_row(row);
                this.redraw(Region::Page, cx);
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_long_chat_keeps_only_your_messages() {
        let short = [Block::Item(0), Block::Steps { key: 1, items: vec![1], tool_count: 1 }, Block::Item(2), Block::Notes(vec![3])];
        assert_eq!(ticks_of(&short, |index| index == 0), [(0, Tick::Yours), (1, Tick::Steps), (2, Tick::Answer)]);
        let long: Vec<Block> = (0..60).map(Block::Item).collect();
        assert_eq!(ticks_of(&long, |index| index % 2 == 0).len(), 30);
        let longer: Vec<Block> = (0..200).map(Block::Item).collect();
        let ticks = ticks_of(&longer, |index| index % 2 == 0);
        assert_eq!((ticks.len(), ticks.last().map(|tick| tick.0)), (MOST_TICKS, Some(198)));
    }
}
