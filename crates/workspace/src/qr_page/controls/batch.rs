//! Batch QR: paste links, get one sticker each.

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gpui_kit::*;
use qr_studio::document::Layout;

use super::widgets::section;
use crate::qr_page::QrStudioView;

impl QrStudioView {
    pub(super) fn render_batch_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.document.batch.len();
        let pages = qr_studio::render::page_count(&self.document);
        let per_sheet = match self.document.layout {
            Layout::Sticker { rows, columns } => rows * columns,
            _ => 8,
        };
        let summary = if count == 0 { format!("Pasted links become stickers, {per_sheet} to a sheet.") } else { format!("{count} stickers · {pages} {}", if pages == 1 { "page" } else { "pages" }) };
        let mut column = v_flex().gap_2().child(Textarea::new(&self.batch_area)).child(div().text_xs().text_color(cx.theme().muted_foreground).child(summary));
        if count > 0 {
            column = column.child(Button::new("qr-batch-clear").outline().xsmall().label("Clear list").on_click(cx.listener(|this, _, window, cx| {
                this.batch_area.update(cx, |area, cx| area.set_value("", window, cx));
            })));
        }
        section("Batch QR", cx).child(column)
    }
}
