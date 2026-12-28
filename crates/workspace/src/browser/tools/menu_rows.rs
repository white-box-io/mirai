//! Row builders of the Tools menu: a tool row (icon, name, a quiet hint on the right such as "F12"),
//! a checkable switch row, and the row of recently picked colour swatches.

use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use serde_json::json;

use crate::MiraiWindow;

/// What a menu row runs on the browser tab it was opened for.
pub(super) type ToolAction = fn(&mut MiraiWindow, u32, &mut Window, &mut Context<MiraiWindow>);

const SWATCH: Pixels = px(18.);

/// A click handler that runs `action` for tab `id`.
pub(super) fn run_tool(view: &Entity<MiraiWindow>, id: u32, action: ToolAction) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let view = view.clone();
    move |_, window, cx| view.update(cx, |this, cx| action(this, id, window, cx))
}

/// Icon, name and an optional hint in muted small text at the right edge.
pub(super) fn tool_row(label: &'static str, icon: &'static str, hint: Option<SharedString>, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .flex_1()
            .min_w_0()
            .gap_4()
            .justify_between()
            .child(div().truncate().child(label))
            .children(hint.clone().map(|hint| div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(hint)))
    })
    .icon(ui::mirai_icon(icon))
    .search_text(label)
    .on_click(on_click)
}

/// A row that switches something on or off; the check mark shows when it is on.
pub(super) fn switch_row(label: &'static str, icon: &'static str, on: bool, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> PopupMenuItem {
    PopupMenuItem::new(label).icon(ui::mirai_icon(icon)).checked(on).on_click(on_click)
}

/// "#rrggbb" as a colour; grey for anything else.
fn swatch_colour(hex: &str) -> Rgba {
    hex.strip_prefix('#').and_then(|digits| u32::from_str_radix(digits, 16).ok()).map_or(rgb(0x888888), rgb)
}

/// The recently picked colours as swatches; a click copies that colour again.
pub(super) fn recent_colours_row(colours: Vec<String>, view: Entity<MiraiWindow>) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| {
        let border = cx.theme().border;
        let swatches = colours.iter().enumerate().map(|(index, hex)| {
            let (view, copied) = (view.clone(), hex.clone());
            div()
                .id(("tool-recent-colour", index))
                .size(SWATCH)
                .flex_none()
                .rounded(ui::kit::tokens::radius_md())
                .border_1()
                .border_color(border)
                .bg(swatch_colour(hex))
                .cursor_pointer()
                .on_click(move |_, _, cx| view.update(cx, |this, cx| this.on_tool_message(&json!({ "kind": "tool-copy", "text": copied, "colour": true }), cx)))
        });
        h_flex().flex_1().gap_1p5().py_1().children(swatches)
    })
    .search_text("recent colours")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn swatch_colours_come_from_the_hex() {
        assert_eq!(swatch_colour("#ff0000"), rgb(0xff0000));
        assert_eq!(swatch_colour("red"), rgb(0x888888));
    }
}
