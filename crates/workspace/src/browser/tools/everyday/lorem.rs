//! Lorem ipsum filler: pick a size, and it is typed into the field the page has focused.

use gpui_kit::component::button::Button;
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;

use super::fill_field::fill_focused_field;
use super::lorem_text::{LoremSize, lorem_text};
use crate::MiraiWindow;
use crate::browser::tools::dev::close_footer;
use crate::window_notices::NoticeExt as _;

const CHOICES: [(&str, LoremSize); 3] = [("1 sentence", LoremSize::Sentence), ("1 paragraph", LoremSize::Paragraph), ("3 paragraphs", LoremSize::ThreeParagraphs)];

impl MiraiWindow {
    pub(crate) fn browser_tool_lorem(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.tool_engine(id).is_none() {
            return;
        }
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let buttons = CHOICES.iter().enumerate().map(|(index, (label, size))| {
                let (view, size) = (view.clone(), *size);
                Button::new(("lorem-size", index)).label(*label).outline().w_full().on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| this.fill_with_lorem(id, size, window, cx));
                    window.close_dialog(cx);
                })
            });
            dialog.title("Lorem ipsum filler").w(px(360.)).child(v_flex().gap_2().children(buttons)).footer(close_footer())
        });
    }

    fn fill_with_lorem(&mut self, id: u32, size: LoremSize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        fill_focused_field(&engine, &lorem_text(size), window, cx, |this: &mut MiraiWindow, filled, cx| {
            this.hub.read_notice(if filled { "Filled the field".to_string() } else { "Click a text field in the page first".to_string() });
            cx.notify();
        });
    }
}
