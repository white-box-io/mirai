//! Sample text filler: a size picked in the Tools submenu is typed into the field the page has focused.

use gpui_kit::*;

use super::fill_field::fill_focused_field;
use super::lorem_text::{LoremSize, lorem_text};
use crate::MiraiWindow;
use crate::window_notices::NoticeExt as _;

/// The sizes the submenu offers, smallest first.
pub(crate) const LOREM_CHOICES: [(&str, LoremSize); 3] = [("1 sentence", LoremSize::Sentence), ("1 paragraph", LoremSize::Paragraph), ("3 paragraphs", LoremSize::ThreeParagraphs)];

impl MiraiWindow {
    pub(crate) fn browser_tool_fill_lorem(&mut self, id: u32, size: LoremSize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        fill_focused_field(&engine, &lorem_text(size), window, cx, |this: &mut MiraiWindow, filled, cx| {
            this.hub.read_notice(if filled { "Filled the field".to_string() } else { "Click a text field in the page first".to_string() });
            cx.notify();
        });
    }
}
