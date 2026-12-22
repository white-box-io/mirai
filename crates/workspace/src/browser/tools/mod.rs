//! The "Tools" button in the browser toolbar. The menu's layout is in `menu.rs`, its rows in `menu_rows.rs`.
//! Inspect overlays live in `design/`, page tests in `dev/`, helpers in `everyday/`.

mod design;
mod dev;
mod everyday;
mod menu;
mod menu_rows;
mod messages;
mod recent_colours;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;

/// Drops per-tab state when a tab closes.
pub(crate) fn forget_tab(id: u32) {
    dev::forget_tab(id);
}

const TOOLS_ICON: Pixels = px(18.);
/// Wide enough for a name and its hint ("F12", "QR code") on one line.
const MENU_WIDTH: Pixels = px(272.);

impl MiraiWindow {
    pub(crate) fn render_tools_button(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        Button::new("browser-tools")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-tools").size(TOOLS_ICON).text_color(cx.theme().muted_foreground))
            .tooltip("Tools")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| ui::picker_menu(menu::build_tools_menu(menu, &view, id, window, cx)).min_w(MENU_WIDTH))
            .into_any_element()
    }
}
