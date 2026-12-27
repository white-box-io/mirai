//! Menus the app lays out itself (the sidebar's More menu, the agent menu): small headings, 30 px rows with a 16 px
//! icon, the label and a mono shortcut on the right (`_Memory/design-v2/frames/main-more`).
//! Plain pieces; the app keeps which menu is open and what a row does.

use crate::kit::tokens;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const MENU_PADDING: Pixels = px(6.);
const ROW_HEIGHT: Pixels = px(30.);
const ROW_PADDING_X: Pixels = px(10.);
const ROW_GAP: Pixels = px(10.);
const ROW_ICON: Pixels = px(16.);
const SMALL_SIZE: Pixels = px(11.5);
/// The pin at the right end of an extension row.
pub const PIN_ICON: Pixels = px(16.);

/// The panel: popover fill, hairline border, a soft shadow, `width` wide.
pub fn launcher_surface(width: Pixels, cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .w(width)
        .p(MENU_PADDING)
        .bg(theme.popover)
        .text_color(theme.popover_foreground)
        .rounded(tokens::radius_picker_panel())
        .shadow(crate::kit::menu::menu_shadow(cx))
}

/// A group heading like "Views": 11.5 px, muted.
pub fn launcher_heading(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .pt(px(6.))
        .pb(px(4.))
        .px(ROW_PADDING_X)
        .text_size(SMALL_SIZE)
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// The 1 px line between groups.
pub fn launcher_separator(cx: &App) -> Div {
    div().my(px(6.)).mx(px(4.)).h(tokens::ONE_PX).bg(theme::palette(cx).menu_line)
}

/// One row: icon, label and, when given, the shortcut in mono on the right. `active` marks what shows now.
/// Add `.on_click` and any trailing child (a pin) at the call site.
pub fn launcher_row(id: impl Into<ElementId>, icon: AnyElement, label: impl Into<SharedString>, shortcut: Option<SharedString>, active: bool, cx: &App) -> Stateful<Div> {
    let palette = theme::palette(cx);
    let label_color = if active { palette.text } else { palette.text_soft };
    h_flex()
        .id(id)
        .w_full()
        .h(ROW_HEIGHT)
        .flex_none()
        .px(ROW_PADDING_X)
        .gap(ROW_GAP)
        .items_center()
        .rounded(tokens::radius_picker_option())
        .cursor_pointer()
        .text_size(crate::kit::scale::TypeStyle::Body.size(cx))
        .text_color(label_color)
        .when(active, |row| row.bg(palette.menu_selected))
        .hover(move |row| row.bg(palette.menu_hover).text_color(palette.text))
        .child(div().flex_none().size(ROW_ICON).flex().items_center().justify_center().child(icon))
        .child(div().flex_1().min_w_0().truncate().child(label.into()))
        .children(shortcut.map(|keys| launcher_shortcut(keys, cx)))
}

/// A row icon from Mirai's icon set, muted, or in the accent colour when `active`.
pub fn launcher_icon(name: &'static str, active: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let color = if active { theme.foreground } else { theme.muted_foreground };
    Icon::empty().path(format!("mirai-icons/{name}.svg")).size(ROW_ICON).text_color(color).into_any_element()
}

fn launcher_shortcut(keys: SharedString, cx: &App) -> Div {
    let theme = cx.theme();
    div().flex_none().font_family(theme.mono_font_family.clone()).text_size(SMALL_SIZE).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(keys)
}

/// "ctrl-shift-f" becomes "Ctrl Shift F"; a chord's two strokes stay apart ("Ctrl K, Ctrl S").
pub fn shortcut_label(key: &str) -> String {
    key.split_whitespace().map(chord_label).collect::<Vec<_>>().join(", ")
}

fn chord_label(chord: &str) -> String {
    // "ctrl--" is Ctrl and the minus key: the empty part before the last dash is the key itself.
    let mut parts: Vec<&str> = chord.split('-').collect();
    if chord.ends_with("--") {
        parts.truncate(parts.len().saturating_sub(2));
        parts.push("-");
    }
    parts.into_iter().filter(|part| !part.is_empty()).map(key_label).collect::<Vec<_>>().join(" ")
}

fn key_label(part: &str) -> String {
    match part {
        "ctrl" => "Ctrl".into(),
        "shift" => "Shift".into(),
        "alt" => "Alt".into(),
        "cmd" | "super" | "win" => "Win".into(),
        other => {
            let mut letters = other.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shortcut_label;

    #[test]
    fn shortcuts_read_like_the_design() {
        assert_eq!(shortcut_label("ctrl-shift-f"), "Ctrl Shift F");
        assert_eq!(shortcut_label("ctrl-alt-t"), "Ctrl Alt T");
        assert_eq!(shortcut_label("ctrl-k ctrl-s"), "Ctrl K, Ctrl S");
        assert_eq!(shortcut_label("ctrl--"), "Ctrl -");
        assert_eq!(shortcut_label("f12"), "F12");
    }
}
