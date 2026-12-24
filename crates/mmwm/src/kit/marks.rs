//! The small marks that show state: a thread's ring, the unread dot and the 3 × 3 working grid. The moving
//! ones are drawn from the window's pulse frame (see `window::pulse`), so they ask for no frames of their own.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::data::thread_status::RowPhase;
use crate::look;

const RING: Pixels = px(14.);
/// Pulse frames in one turn of the working ring.
const RING_TURN: u32 = 16;
/// Pulse frames in one sweep of the working grid.
const DRIVE_CYCLE: f32 = 7.;
const DRIVE_CELL: Pixels = px(3.);

/// Dashed and turning while it works, plain otherwise; the row spells out the states you can act on.
fn ring_icon(phase: RowPhase) -> &'static str {
    if phase == RowPhase::Working { "mirai-icons/circle-dashed.svg" } else { "mirai-icons/circle.svg" }
}

pub fn status_ring(phase: RowPhase, frame: u32, cx: &App) -> Svg {
    let ring = svg().path(ring_icon(phase)).size(RING).flex_none().text_color(look::phase_color(phase, cx));
    match phase {
        RowPhase::Working => ring.with_transformation(Transformation::rotate(percentage((frame % RING_TURN) as f32 / RING_TURN as f32))),
        _ => ring,
    }
}

/// The agent's real logo.
pub fn provider_logo(provider: &str, size: Pixels, cx: &App) -> AnyElement {
    ui::brand_icon(provider, size, cx.theme())
}

pub fn unread_dot(cx: &App) -> Div {
    div().size(px(6.)).flex_none().rounded_full().bg(look::ink(cx))
}

/// How lit a cell is (0.15 to 1): a front of light sweeps from the left middle to the right.
fn cell_light(index: usize, frame: u32) -> f32 {
    let (row, column) = (index / 3, index % 3);
    let delay = (column + row.abs_diff(1)) as f32 / DRIVE_CYCLE;
    let phase = (frame as f32 / DRIVE_CYCLE - delay).rem_euclid(1.);
    let wave = (1. - (phase * std::f32::consts::TAU).cos()) / 2.;
    0.15 + 0.85 * wave * wave
}

pub fn drive_mark(frame: u32, cx: &App) -> Div {
    let color = look::working(cx);
    let cell = move |index: usize| div().size(DRIVE_CELL).bg(color.opacity(cell_light(index, frame)));
    let row_of_cells = move |row: usize| div().flex().gap(px(1.)).children((0..3).map(move |column| cell(row * 3 + column)));
    div().flex().flex_col().flex_none().gap(px(1.)).children((0..3).map(row_of_cells))
}

#[cfg(test)]
mod tests {
    use super::cell_light;

    #[::core::prelude::v1::test]
    fn the_light_moves_and_stays_in_range() {
        for frame in 0..30 {
            for index in 0..9 {
                assert!((0.149..=1.001).contains(&cell_light(index, frame)));
            }
        }
        assert!((cell_light(3, 0) - cell_light(3, 3)).abs() > 0.1);
    }
}
