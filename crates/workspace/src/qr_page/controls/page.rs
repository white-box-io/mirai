//! Layout (poster, stickers, table tent) and paper (size, orientation, custom size with a unit).

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use qr_studio::document::Layout;
use qr_studio::page::{Orientation, PaperSize, Unit};
use ui::{segment, segmented};

use super::widgets::{chip, chip_row, section, small_label};
use crate::qr_page::QrStudioView;
use crate::qr_page::fields::Field;

impl QrStudioView {
    pub(super) fn render_layout_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let layout = self.document.layout;
        let options = [("Single poster", Layout::Single), ("Sticker sheet", Layout::Sticker { rows: 4, columns: 2 }), ("Table tent", Layout::TableTent)];
        let mut chips = chip_row();
        for (label, option) in options {
            let selected = std::mem::discriminant(&layout) == std::mem::discriminant(&option);
            chips = chips.child(chip(format!("qr-layout-{label}"), label, selected).on_click(cx.listener(move |this, _, window, cx| {
                if std::mem::discriminant(&this.document.layout) != std::mem::discriminant(&option) {
                    this.set_layout(option, window, cx);
                }
            })));
        }
        let grid = matches!(layout, Layout::Sticker { .. }).then(|| h_flex().gap_2().items_center().child(small_label("Rows × cols", cx)).child(div().w(px(64.)).child(self.text_input(Field::Rows))).child(div().text_xs().child("×")).child(div().w(px(64.)).child(self.text_input(Field::Columns))));
        let tent_hint = (layout == Layout::TableTent).then(|| div().text_xs().text_color(cx.theme().muted_foreground).child("Design the bottom half. The top half is turned upside down so it reads from both sides."));
        section("Layout", cx).child(chips).children(grid).children(tent_hint)
    }

    pub(super) fn render_page_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = self.document.page;
        let mut sizes = chip_row();
        for size in PaperSize::ALL {
            sizes = sizes.child(chip(format!("qr-paper-{}", size.label()), size.label(), page.size == size).on_click(cx.listener(move |this, _, window, cx| {
                this.edit(cx, move |document| {
                    if size == PaperSize::Custom {
                        let (width, height) = document.page.dimensions_mm();
                        document.page.custom_width_mm = width;
                        document.page.custom_height_mm = height;
                        document.page.orientation = Orientation::Portrait;
                    }
                    document.page.size = size;
                });
                this.sync_fields(window, cx);
            })));
        }
        let orientation = segmented(cx)
            .child(segment("qr-portrait", "Portrait", page.orientation == Orientation::Portrait, true, cx).on_click(cx.listener(|this, _, window, cx| this.set_orientation(Orientation::Portrait, window, cx))))
            .child(segment("qr-landscape", "Landscape", page.orientation == Orientation::Landscape, false, cx).on_click(cx.listener(|this, _, window, cx| this.set_orientation(Orientation::Landscape, window, cx))));
        let custom = (page.size == PaperSize::Custom).then(|| self.custom_size_rows(cx));
        section("Page size", cx).child(sizes).child(orientation).children(custom)
    }

    fn set_orientation(&mut self, orientation: Orientation, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(cx, move |document| {
            if document.page.size == PaperSize::Custom {
                let (width, height) = document.page.dimensions_mm();
                let (long, short) = (width.max(height), width.min(height));
                let (new_width, new_height) = if orientation == Orientation::Landscape { (long, short) } else { (short, long) };
                document.page.custom_width_mm = new_width;
                document.page.custom_height_mm = new_height;
            }
            document.page.orientation = orientation;
        });
        self.sync_fields(window, cx);
    }

    fn custom_size_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current_unit = self.document.page.unit;
        let mut units = segmented(cx);
        for (index, unit) in Unit::ALL.into_iter().enumerate() {
            units = units.child(segment(format!("qr-unit-{}", unit.label()), unit.label(), current_unit == unit, index == 0, cx).on_click(cx.listener(move |this, _, window, cx| {
                this.edit(cx, move |document| document.page.unit = unit);
                this.sync_fields(window, cx);
            })));
        }
        v_flex().gap_2().child(h_flex().gap_2().items_center().child(div().flex_1().child(self.text_input(Field::CustomWidth))).child(div().text_xs().text_color(cx.theme().muted_foreground).child("×")).child(div().flex_1().child(self.text_input(Field::CustomHeight))).child(units))
    }
}
