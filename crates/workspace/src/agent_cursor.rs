//! The agent's cursor, drawn like the browser's agent presence: a pastel outline arrow, a name chip under it,
//! and a rounded frame around the element it is on. Shown while the agent is busy.

use gpui_kit::*;

/// Same pastel as the browser cursor (oklch 0.76 0.07 230), in sRGB.
const AGENT_FILL: u32 = 0xA9B6CE;
const AGENT_INK: u32 = 0x1F2330;
const POINTER_SIZE: f32 = 22.;
/// The arrow's tip sits at (17.4, 4.6) of its 22 px box.
const TIP_X: f32 = 17.4;
const TIP_Y: f32 = 4.6;
const AGENT_NAME: &str = "mirai";

pub(crate) fn render_agent_cursor() -> Option<AnyElement> {
    let aim = ui_probe::agent_aim()?;
    let pointer_left = aim.x - TIP_X;
    let pointer_top = aim.y - TIP_Y;
    let layer = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(pointer(pointer_left, pointer_top))
        .child(name_chip(pointer_left + 16., pointer_top + 18.));
    Some(layer.into_any_element())
}

fn pointer(left: f32, top: f32) -> impl IntoElement {
    svg()
        .absolute()
        .left(px(left))
        .top(px(top))
        .size(px(POINTER_SIZE))
        .path("mirai-icons/agent-pointer.svg")
        .text_color(rgb(AGENT_FILL))
}

fn name_chip(left: f32, top: f32) -> impl IntoElement {
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .px(px(6.))
        .py(px(2.))
        .rounded(ui::kit::scale::radius_none())
        .bg(rgb(AGENT_FILL))
        .text_color(rgb(AGENT_INK))
        .text_size(px(ui::kit::scale::TypeStyle::Caption.base_px()))
        .font_family(theme::CODE_FONT)
        .child(AGENT_NAME)
}

