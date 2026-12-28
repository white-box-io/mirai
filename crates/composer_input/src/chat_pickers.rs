//! Rows for the chat's model and mode menus (like Claude Code in VS Code): a name with a one-line description.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map(|first| first.to_uppercase().chain(characters).collect()).unwrap_or_default()
}

/// A menu row with a name and a muted description under it.
pub fn described_item(name: String, description: Option<String>) -> PopupMenuItem {
    let search_text = format!("{name} {}", description.clone().unwrap_or_default());
    PopupMenuItem::element(move |_, cx| {
        let theme = cx.theme();
        v_flex()
            .py_0p5()
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).child(name.clone()))
            .when_some(description.clone().filter(|text| !text.is_empty()), |row, text| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(text)))
    })
    .search_text(search_text)
}
