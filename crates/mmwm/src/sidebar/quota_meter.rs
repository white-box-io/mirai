//! QUOTA at the sidebar's foot: per provider, 20 small cells, "x% left" and when it resets.
//! Cells turn amber near the limit and red at the end.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::quota::{CellTone, QuotaRow, cells};
use crate::look;

const CELL_WIDTH: Pixels = px(9.5);
const CELL_HEIGHT: Pixels = px(6.);
const CELL_GAP: Pixels = px(2.);

fn cell_color(tone: CellTone, cx: &App) -> Hsla {
    match tone {
        CellTone::Used => look::muted(cx),
        CellTone::Warn => look::amber(cx),
        CellTone::End => look::red(cx),
        CellTone::Empty => look::ink(cx).opacity(0.07),
    }
}

fn meter(used: f32, cx: &App) -> Div {
    h_flex().gap(CELL_GAP).children(cells(used).into_iter().map(|tone| div().w(CELL_WIDTH).h(CELL_HEIGHT).rounded(px(1.)).bg(cell_color(tone, cx))))
}

fn quota_row(row: &QuotaRow, cx: &App) -> Div {
    let left_color = if row.is_low() { look::amber(cx) } else { look::muted(cx) };
    v_flex()
        .gap(px(3.))
        .child(h_flex().items_center().child(div().flex_1().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).child(row.provider.clone())).child(look::mono_text(row.left.clone(), 11., left_color, cx)))
        .child(meter(row.used, cx))
        .when(!row.resets.is_empty(), |column| column.child(look::mono_text(row.resets.clone(), 10., look::faint(cx), cx)))
}

impl MmwmWindow {
    pub(super) fn render_quota(&self, cx: &App) -> impl IntoElement + use<> {
        let rows = &self.snapshot.quota;
        v_flex()
            .px(px(10.))
            .pt(px(10.))
            .gap(px(10.))
            .border_t_1()
            .border_color(look::hairline(cx))
            .when(!rows.is_empty(), |block| {
                block
                    .child(h_flex().child(look::mono_text("QUOTA", 10., look::muted(cx), cx)).child(div().flex_1()).child(look::mono_text("today", 10., look::faint(cx), cx)))
                    .children(rows.iter().map(|row| quota_row(row, cx)))
            })
    }
}
