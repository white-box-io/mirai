use std::ops::Range;
use std::time::{Duration, Instant};

use gpui_component::input::{RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::EditorPane;

/// How long the edit highlight and its caption stay visible.
pub const FLASH_TIME: Duration = Duration::from_secs(3);

/// How recent an agent's edit must be to name it in the caption.
pub const LIVE_EDIT_WINDOW: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashKind { Added, Changed }

pub fn changed_line_ranges(old: &str, new: &str) -> Vec<(Range<usize>, FlashKind)> {
    use similar::{ChangeTag, TextDiff};
    let mut ranges = Vec::new();
    let mut offset = 0;
    for change in TextDiff::from_lines(old, new).iter_all_changes() {
        match change.tag() {
            ChangeTag::Delete => {}
            ChangeTag::Insert | ChangeTag::Equal => {
                let text = change.value();
                if change.tag() == ChangeTag::Insert {
                    ranges.push((offset..offset + text.len(), FlashKind::Added));
                }
                offset += text.len();
            }
        }
    }
    // Adjacent replacement insertions are changed lines, not additions.
    let diff = TextDiff::from_lines(old, new);
    let mut out = Vec::new();
    let mut offset = 0;
    let mut pending_delete = false;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Delete => pending_delete = true,
            ChangeTag::Insert => {
                let kind = if pending_delete { FlashKind::Changed } else { FlashKind::Added };
                let text = change.value();
                out.push((offset..offset + text.len(), kind));
                offset += text.len();
                pending_delete = false;
            }
            ChangeTag::Equal => { offset += change.value().len(); pending_delete = false; }
        }
    }
    out
}

#[derive(Default)]
pub struct AgentFlash {
    collection: Option<RangeDecorationCollection>,
    task: Option<Task<()>>,
    /// First changed block and when it was shown: where the agent caption is drawn.
    caption: Option<Caption>,
}

pub struct Caption {
    pub offset: usize,
    pub agent: String,
    shown: Instant,
}

impl AgentFlash {
    /// The caption, while it is still within `FLASH_TIME`.
    pub fn live_caption(&self) -> Option<&Caption> {
        self.caption.as_ref().filter(|caption| caption.shown.elapsed() < FLASH_TIME)
    }

    pub fn show(&mut self, editor: &Entity<gpui_component::input::EditorState>, ranges: Vec<(Range<usize>, FlashKind)>, agent: String, cx: &mut Context<impl Render>) {
        self.caption = ranges.first().map(|(range, _)| Caption { offset: range.start, agent, shown: Instant::now() });
        let theme = cx.theme().clone();
        let decorations = ranges.into_iter().map(|(range, kind)| {
            let color = match kind { FlashKind::Added => theme.success, FlashKind::Changed => theme.warning }.opacity(0.18);
            RangeDecoration::new(range).with_style(RangeDecorationStyle::Fill).with_color(color)
        }).collect::<Vec<_>>();
        let collection = match self.collection.clone() {
            Some(collection) => {
                collection.set(decorations, cx);
                collection
            }
            None => {
                let collection = editor.update(cx, |state, cx| state.create_range_decorations_collection(decorations, cx));
                self.collection = Some(collection.clone());
                collection
            }
        };
        self.task = Some(cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(FLASH_TIME).await;
            let _ = cx.update(|cx| collection.set(Vec::new(), cx));
            let _ = pane.update(cx, |_, cx| cx.notify());
        }));
    }
}

impl EditorPane {
    /// "Agent edited" caption at the first changed line, drawn over the text for `FLASH_TIME`.
    pub(crate) fn render_agent_caption(&self, cx: &App) -> Option<AnyElement> {
        let file = self.files.get(self.active)?;
        let caption = file.agent_flash.live_caption()?;
        let state = file.editor.read(cx);
        let bounds = state.range_to_bounds(&(caption.offset..caption.offset))?;
        let area = self.text_area.get();
        let theme = cx.theme();
        let left = bounds.left() - area.origin.x;
        let top = bounds.top() - area.origin.y;
        let bar = div()
            .absolute()
            .left(left - px(3.))
            .top(top)
            .w(px(2.))
            .h(bounds.size.height)
            .bg(theme.ring);
        let label = div()
            .absolute()
            .left(left)
            .top(top - px(18.))
            .px_1p5()
            .rounded(ui::kit::tokens::radius_md())
            .bg(theme.ring)
            .text_color(theme.primary_foreground)
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .child(format!("{} edited", caption.agent));
        Some(div().absolute().top_0().left_0().size_full().overflow_hidden().child(bar).child(label).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn no_change_is_empty() { assert!(changed_line_ranges("a\n", "a\n").is_empty()); }

    #[::core::prelude::v1::test]
    fn inserted_line_is_added() { assert_eq!(changed_line_ranges("a\n", "a\nb\n")[0].1, FlashKind::Added); }

    #[::core::prelude::v1::test]
    fn replaced_line_is_changed() { assert_eq!(changed_line_ranges("a\n", "b\n")[0].1, FlashKind::Changed); }
}
