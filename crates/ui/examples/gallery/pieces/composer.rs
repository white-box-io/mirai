//! The message box from `ui::kit::composer`: the box, the buttons and the model, effort and mode chips.

use super::row;
use crate::catalog::{Piece, Shared};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Size, h_flex};
use gpui_kit::*;
use ui::kit::composer;

const GROUP: &str = "Composer";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Composer box", GROUP, "composer_frame with text area, chips, queue and send. Model pill shows a fixed name.", composer_box).wide().search_words("message input chat send textarea frame"),
        Piece::new("Composer buttons", GROUP, "send_button (idle, ready, running), queue_button, add_button.", buttons).search_words("send stop queue plus add"),
        Piece::new("Model and effort chips", GROUP, "model_chip_content, effort_chip_content, mode_chip_content in pill.", chips).wide().search_words("pill model provider effort mode picker thinking"),
        Piece::new("Effort bars", GROUP, "effort_bars at each level.", effort_bars).search_words("thinking level"),
    ]
}

fn text_area(shared: &Shared) -> Textarea {
    Textarea::new(&shared.composer_text).appearance(false).bordered(false).with_size(Size::Small).px(px(0.)).text_size(px(14.))
}

fn effort_levels() -> Vec<String> {
    ["low", "medium", "high"].map(String::from).to_vec()
}

fn model_pill(theme: &Theme) -> AnyElement {
    let content = composer::model_chip_content("codex", "gpt-5.5-codex".to_string(), false, theme);
    composer::pill("gallery-model-pill", true, theme).child(content).tooltip("Codex 01 · gpt-5.5-codex").into_any_element()
}

fn effort_pill(theme: &Theme) -> AnyElement {
    let levels = effort_levels();
    let chosen = "medium".to_string();
    let content = composer::effort_chip_content(&levels, Some(&chosen), "Medium".to_string(), theme);
    composer::pill("gallery-effort-pill", false, theme).child(content).tooltip("Thinking effort").into_any_element()
}

fn mode_pill(theme: &Theme) -> AnyElement {
    composer::pill("gallery-mode-pill", false, theme).child(composer::mode_chip_content("Ask first".to_string(), theme)).tooltip("Approval mode").into_any_element()
}

fn composer_box(shared: &Shared, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let focused = shared.composer_text.read(cx).focus_handle(cx).is_focused(window);
    let left = h_flex().flex_1().min_w_0().overflow_hidden().gap(px(8.)).items_center().child(composer::add_button("gallery-plus", &theme)).child(model_pill(&theme)).child(effort_pill(&theme)).child(mode_pill(&theme));
    let right = h_flex().flex_none().gap(px(8.)).items_center().child(composer::queue_button("gallery-queue", true, &theme)).child(composer::send_button("gallery-send", false, true, &theme));
    let controls = composer::control_row().child(left).child(right).into_any_element();
    composer::composer_frame("gallery-composer", focused, false, &theme, vec![text_area(shared).into_any_element(), controls])
}

fn buttons(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    row()
        .child(composer::send_button("gallery-send-empty", false, false, &theme))
        .child(composer::send_button("gallery-send-ready", false, true, &theme))
        .child(composer::send_button("gallery-send-running", true, true, &theme))
        .child(composer::queue_button("gallery-queue-empty", false, &theme))
        .child(composer::queue_button("gallery-queue-ready", true, &theme))
        .child(composer::add_button("gallery-add", &theme))
        .into_any_element()
}

fn chips(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    row().child(model_pill(&theme)).child(effort_pill(&theme)).child(mode_pill(&theme)).into_any_element()
}

fn effort_bars(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let levels = effort_levels();
    let (low, high) = (levels[0].clone(), levels[2].clone());
    row()
        .gap_4()
        .child(composer::effort_bars(&levels, None, &theme))
        .child(composer::effort_bars(&levels, Some(&low), &theme))
        .child(composer::effort_bars(&levels, Some(&high), &theme))
        .into_any_element()
}
