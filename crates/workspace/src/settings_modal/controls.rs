//! The five controls a settings row uses: switch, dropdown, number stepper, segmented choice, button.
//! Each one writes its setting by key through `set_setting`.

use super::*;
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use serde_json::Value;
use ui::kit::tokens::{border, button_radius, foreground, row_hover, secondary_fill, text_ui};

use super::change::set_setting;

const CONTROL_HEIGHT: f32 = 28.;
const STEPPER_VALUE_WIDTH: f32 = 48.;
const MAX_SEGMENTS: usize = 3;
const TEXT_FIELD_WIDTH: f32 = 220.;

pub(super) fn element_id(prefix: &str, key: &str) -> ElementId {
    ElementId::Name(format!("{prefix}-{key}").into())
}

pub(super) fn switch_control(key: &'static str, on: bool) -> impl IntoElement {
    Switch::new(element_id("switch", key)).checked(on).on_click(move |checked: &bool, _, cx| {
        agent::sounds::play(agent::sounds::Sound::Toggle);
        set_setting(key, Value::Bool(*checked), cx);
    })
}

/// `-  value  +` with the value in the code font.
pub(super) fn stepper_control(key: &'static str, value: f64, range: agent::user_settings::definition::NumberRange, cx: &App) -> impl IntoElement {
    let step_button = |label: &'static str, icon: &'static str, target: f64| {
        Button::new(element_id(label, key))
            .outline()
            .with_size(px(CONTROL_HEIGHT))
            .icon(ui::mirai_icon(icon))
            .tooltip(label)
            .disabled(target < range.min || target > range.max)
            .on_click(move |_, _, cx| set_setting(key, agent::user_settings::definition::number_value(target), cx))
    };
    let shown = if value.fract() == 0. { format!("{value:.0}") } else { format!("{value:.1}") };
    h_flex()
        .gap_1()
        .items_center()
        .child(step_button("Decrease", "minus", round_step(value - range.step)))
        .child(div().w(px(STEPPER_VALUE_WIDTH)).flex().justify_center().font_family(cx.theme().mono_font_family.clone()).text_size(text_ui(cx)).text_color(foreground(cx)).child(shown))
        .child(step_button("Increase", "plus", round_step(value + range.step)))
}

/// Steps of 0.1 pick up float noise (0.30000000000000004); keep one decimal.
fn round_step(value: f64) -> f64 {
    (value * 10.).round() / 10.
}

/// A row of tiles, one chosen. Fits up to three options; more go in a dropdown.
pub(super) fn segmented_control(key: &'static str, options: &'static [&'static str], current: &str, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let hover_fill = row_hover(cx);
    let tiles = options.iter().map(|&option| {
        let chosen = option == current;
        h_flex()
            .id(element_id(&format!("segment-{option}"), key))
            .h(px(CONTROL_HEIGHT))
            .px_2p5()
            .items_center()
            .rounded(button_radius())
            .border_1()
            .border_color(border(cx))
            .text_size(text_ui(cx))
            .cursor_pointer()
            .when(chosen, |tile| tile.bg(secondary_fill(cx)).text_color(theme.foreground))
            .when(!chosen, |tile| tile.text_color(theme.muted_foreground).hover(move |style| style.bg(hover_fill)))
            .child(option_label(option))
            .on_click(move |_, _, cx| set_setting(key, Value::String(option.to_string()), cx))
    });
    h_flex().gap_1().items_center().children(tiles)
}

pub(crate) fn dropdown_control(key: &'static str, options: &'static [&'static str], current: &str) -> impl IntoElement {
    Button::new(element_id("dropdown", key)).outline().label(option_label(current)).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
        let mut menu = ui::picker_menu(menu);
        for &option in options {
            menu = menu.item(PopupMenuItem::new(option_label(option)).on_click(move |_, _, cx| set_setting(key, Value::String(option.to_string()), cx)));
        }
        menu
    })
}

/// A choice setting: tiles for a few options, a dropdown for more.
pub(super) fn choice_control(key: &'static str, options: &'static [&'static str], current: &str, cx: &App) -> AnyElement {
    if options.len() <= MAX_SEGMENTS {
        segmented_control(key, options, current, cx).into_any_element()
    } else {
        dropdown_control(key, options, current).into_any_element()
    }
}

pub(super) fn text_control(input: &Entity<InputState>) -> impl IntoElement {
    div().w(px(TEXT_FIELD_WIDTH)).max_w_full().child(Input::new(input))
}

/// The words a stored option value is shown with.
pub(super) fn option_label(value: &str) -> String {
    match value {
        "" => "First installed".to_string(),
        "lf" => "LF".to_string(),
        "crlf" => "CRLF".to_string(),
        "utf8" => "UTF-8".to_string(),
        "utf8bom" => "UTF-8 with BOM".to_string(),
        "utf16le" => "UTF-16 LE".to_string(),
        "utf16be" => "UTF-16 BE".to_string(),
        "windows1252" => "Windows 1252".to_string(),
        "iso88591" => "ISO 8859-1".to_string(),
        "pwsh" => "PowerShell 7".to_string(),
        "powershell" => "Windows PowerShell".to_string(),
        "cmd" => "Command Prompt".to_string(),
        "gitbash" => "Git Bash".to_string(),
        "wsl" => "WSL".to_string(),
        other => capitalised(other),
    }
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn options_have_readable_labels() {
        assert_eq!(option_label("sharp"), "Sharp");
        assert_eq!(option_label("crlf"), "CRLF");
        assert_eq!(option_label("utf8"), "UTF-8");
        assert_eq!(option_label(""), "First installed");
    }

    #[::core::prelude::v1::test]
    fn stepper_values_drop_float_noise() {
        assert_eq!(round_step(1.2 + 0.1), 1.3);
        assert_eq!(round_step(15.), 15.);
    }
}
