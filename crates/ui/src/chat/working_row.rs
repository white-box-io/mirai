//! The live row under a running conversation: the loader, what the agent is on, and for how long.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;

use crate::{animation_gate, synara, working_loader};

fn elapsed_label(seconds: u64) -> String {
    if seconds < 60 { format!("{seconds}s") } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

pub fn working_line(seconds: u64, cx: &mut App) -> AnyElement {
    working_row("Working", "", seconds, cx)
}

/// Only the loader moves; the words stand still.
pub fn working_row(verb: &str, object: &str, seconds: u64, cx: &mut App) -> AnyElement {
    let palette = theme::palette(cx);
    let mono_font = cx.theme().mono_font_family.clone();
    let (text_size, mono_size) = (synara::ui_size(cx), synara::ui_sm_size(cx));
    let (verb, object, elapsed) = (verb.to_string(), object.to_string(), elapsed_label(seconds));
    animation_gate::animate_in_own_view(cx, "working-line", move || {
        h_flex()
            .w_full()
            .min_w_0()
            .h(px(28.))
            .gap(px(8.))
            .items_center()
            .text_size(text_size)
            .child(working_loader(agent::store::working_animation(), palette.text))
            .child(div().flex_none().text_color(palette.text).child(verb.clone()))
            .child(div().flex_1().min_w_0().truncate().font_family(mono_font.clone()).text_size(mono_size).text_color(palette.text_muted).child(object.clone()))
            .child(div().flex_none().font_family(mono_font.clone()).text_size(mono_size).text_color(palette.text_muted).child(elapsed.clone()))
            .into_any_element()
    })
}
