//! Thinking: the level in large type beside a ramp of dots that grows from the lowest level to the highest. Click
//! a level, or use Left and Right. The chip's small dot block is here too.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ModelPicker;
use super::data::ThreadModels;
use crate::chat_pickers::capitalized;

const DOT: f32 = 4.;
const DOT_STEP: f32 = 7.;
const RAMP_ROWS: usize = 6;
const RAMP_HEIGHT: Pixels = px(42.);

/// A steady "random" 0..1 for a column, so the ramp's edge looks grainy and never flickers.
fn grain(column: usize) -> f32 {
    ((column as u32).wrapping_mul(2_654_435_761) >> 16 & 0xff) as f32 / 255.
}

/// How many dots stand in a column at `place` (0 = lowest level's start, 1 = highest level's end).
fn dots_in_column(place: f32, column: usize) -> usize {
    let height = 1. + place.clamp(0., 1.) * (RAMP_ROWS - 1) as f32;
    ((height + grain(column) * 0.6).floor() as usize).clamp(1, RAMP_ROWS)
}

/// One level's part of the ramp, painted at once.
fn ramp_part(level: usize, levels: usize, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let columns = (f32::from(bounds.size.width) / DOT_STEP) as usize;
            for column in 0..columns {
                let place = (level as f32 + column as f32 / columns as f32) / levels as f32;
                for row in 0..dots_in_column(place, level * columns + column) {
                    let corner = point(bounds.left() + px(column as f32 * DOT_STEP), bounds.bottom() - px(row as f32 * DOT_STEP + DOT));
                    window.paint_quad(fill(Bounds::new(corner, size(px(DOT), px(DOT))), color));
                }
            }
        },
    )
    .w_full()
    .h(RAMP_HEIGHT)
}

/// Lit columns of the chip's block of five.
fn lit_columns(level: usize, levels: usize) -> usize {
    ((level + 1) * 5).div_ceil(levels.max(1)).min(5)
}

/// The chip's thinking level as an even block of dots, 18 × 10.
pub(crate) fn effort_dots(level: usize, levels: usize, color: Hsla) -> impl IntoElement {
    let lit = lit_columns(level, levels);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            for column in 0..5 {
                for row in 0..3 {
                    let corner = bounds.origin + point(px(column as f32 * 4.), px(row as f32 * 4.));
                    let shade = if column < lit { color } else { color.opacity(0.28) };
                    window.paint_quad(fill(Bounds::new(corner, size(px(2.), px(2.))), shade));
                }
            }
        },
    )
    .flex_none()
    .w(px(18.))
    .h(px(10.))
}

impl ModelPicker {
    pub(super) fn render_thinking(&self, data: &ThreadModels, cx: &mut Context<Self>) -> Option<Div> {
        if data.efforts.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let chosen = data.effort_index();
        let word = data.effort.as_deref().map(capitalized).unwrap_or_else(|| "Default".into());
        let levels = data.efforts.len();
        let parts: Vec<AnyElement> = data
            .efforts
            .iter()
            .enumerate()
            .map(|(index, level)| {
                let is_chosen = chosen == Some(index);
                let color = match chosen {
                    Some(_) if is_chosen => theme.primary,
                    Some(chosen) if index < chosen => theme.muted_foreground,
                    _ => theme.foreground.opacity(0.16),
                };
                let picked = level.clone();
                v_flex()
                    .id(("picker-thinking", index))
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .cursor_pointer()
                    .child(ramp_part(index, levels, color))
                    .child(
                        div()
                            .truncate()
                            .text_size(ui::kit::scale::TypeStyle::Small.size(cx))
                            .text_color(theme.muted_foreground)
                            .when(is_chosen, |label| label.text_color(theme.foreground).font_weight(FontWeight::MEDIUM))
                            .hover(|style| style.text_color(theme.foreground))
                            .child(capitalized(level)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_effort(picked.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        let name = v_flex()
            .w(px(168.))
            .flex_none()
            .gap(px(4.))
            .child(div().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(theme.muted_foreground).child("Thinking"))
            .child(div().text_size(ui::kit::scale::TypeStyle::Display.size(cx)).font_weight(FontWeight::SEMIBOLD).child(word));
        Some(h_flex().w_full().px(px(16.)).py(px(14.)).gap(px(16.)).items_start().border_t_1().border_color(ui::synara::hairline(&theme)).child(name).child(h_flex().flex_1().min_w_0().gap(px(4.)).children(parts)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_ramp_grows_and_stays_in_its_box() {
        assert_eq!(dots_in_column(0., 0), 1);
        assert!(dots_in_column(1., 40) >= RAMP_ROWS - 1);
        assert!((0..200).all(|column| (1..=RAMP_ROWS).contains(&dots_in_column(column as f32 / 200., column))));
    }

    #[::core::prelude::v1::test]
    fn the_chip_is_full_only_at_the_highest_level() {
        assert_eq!(lit_columns(0, 5), 1);
        assert_eq!(lit_columns(4, 5), 5);
        assert_eq!(lit_columns(0, 3), 2);
        assert_eq!(lit_columns(2, 3), 5);
    }
}
