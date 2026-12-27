//! Thinking: the level in large type beside a ramp of striped bars that grows from the lowest level to the
//! highest. Click a level, or use Left and Right.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ModelPicker;
use super::data::ThreadModels;
use crate::chat_pickers::capitalized;

const STRIPE: f32 = 2.;
const STRIPE_STEP: f32 = 4.;
/// The design's four bar heights; other level counts are spread between them.
const BAR_HEIGHTS: [f32; 4] = [8., 16., 26., 38.];

fn bar_height(level: usize, levels: usize) -> f32 {
    let last_stop = BAR_HEIGHTS.len() - 1;
    if levels < 2 {
        return BAR_HEIGHTS[last_stop];
    }
    let place = level.min(levels - 1) as f32 / (levels - 1) as f32 * last_stop as f32;
    let below = (place.floor() as usize).min(last_stop - 1);
    BAR_HEIGHTS[below] + (BAR_HEIGHTS[below + 1] - BAR_HEIGHTS[below]) * (place - below as f32)
}

fn striped_bar(height: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let columns = (f32::from(bounds.size.width) / STRIPE_STEP).ceil() as usize;
            for column in 0..columns {
                let corner = bounds.origin + point(px(column as f32 * STRIPE_STEP), px(0.));
                window.paint_quad(fill(Bounds::new(corner, size(px(STRIPE), bounds.size.height)), color));
            }
        },
    )
    .w_full()
    .h(px(height))
}

impl ModelPicker {
    pub(super) fn render_thinking(&self, data: &ThreadModels, cx: &mut Context<Self>) -> Option<Div> {
        if data.efforts.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let palette = ::theme::palette(cx);
        let small = ui::kit::scale::TypeStyle::Small.size(cx);
        let chosen = data.effort_index();
        let word = data.effort.as_deref().map(capitalized).unwrap_or_else(|| "Default".into());
        let levels = data.efforts.len();
        let parts: Vec<AnyElement> = data
            .efforts
            .iter()
            .enumerate()
            .map(|(index, level)| {
                let is_chosen = chosen == Some(index);
                let lit = chosen.is_some_and(|chosen| index <= chosen);
                let color = if lit { palette.accent.opacity(0.75) } else { theme.foreground.opacity(0.16) };
                let picked = level.clone();
                v_flex()
                    .id(("picker-thinking", index))
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .cursor_pointer()
                    .child(striped_bar(bar_height(index, levels), color))
                    .child(
                        div()
                            .truncate()
                            .text_size(small)
                            .text_color(palette.text_muted)
                            .when(is_chosen, |label| label.text_color(palette.text).font_weight(FontWeight::MEDIUM))
                            .hover(|style| style.text_color(palette.text))
                            .child(capitalized(level)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_effort(picked.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        let name = v_flex()
            .w(px(150.))
            .flex_none()
            .gap(px(2.))
            .child(div().text_size(small).text_color(palette.text_muted).child("Thinking"))
            .child(div().truncate().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(word));
        Some(h_flex().w_full().flex_none().px(px(16.)).py(px(12.)).gap(px(18.)).items_center().border_t_1().border_color(palette.menu_line).child(name).child(h_flex().flex_1().min_w_0().gap(px(6.)).items_end().children(parts)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_ramp_grows_from_the_lowest_bar_to_the_highest() {
        assert_eq!([0, 1, 2, 3].map(|level| bar_height(level, 4)), BAR_HEIGHTS);
        assert_eq!(bar_height(0, 6), 8.);
        assert_eq!(bar_height(5, 6), 38.);
        assert_eq!(bar_height(0, 1), 38.);
        assert!((1..6).all(|level| bar_height(level, 6) > bar_height(level - 1, 6)));
    }
}
