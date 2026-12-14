//! Mirai's real buttons: gpui-component `Button` with the primary look.

use super::row;
use crate::catalog::{Piece, Shared};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _};
use gpui_kit::*;

const GROUP: &str = "Buttons";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Drawer footer", GROUP, "Add-account drawer: outline + primary, default size.", drawer_footer).search_words("cancel sign in primary outline"),
        Piece::new("Variants", GROUP, "Every Button look, default size.", variants).wide().search_words("primary secondary outline ghost link danger warning"),
        Piece::new("Sizes", GROUP, "xsmall, small, default, large.", sizes).search_words("small large xsmall"),
        Piece::new("States", GROUP, "Disabled, loading, selected.", states).search_words("disabled loading selected"),
        Piece::new("Icon buttons", GROUP, "Icon only, ghost and outline, each size.", icon_buttons).search_words("icon only"),
        Piece::new("Label with icon", GROUP, "Icon always sits before the label.", label_with_icon).search_words("icon"),
        Piece::new("Header actions", GROUP, "Accounts page header today: small. To unify.", header_actions).search_words("refresh add account small"),
        Piece::new("Dropdown button", GROUP, "Button with caret and popup menu.", dropdown_button).search_words("menu dropdown popup caret"),
    ]
}

fn drawer_footer(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .child(Button::new("footer-cancel").outline().label("Cancel"))
        .child(Button::new("footer-sign-in").primary().label("Sign in").icon(ui::mirai_icon("chevron-right")))
        .into_any_element()
}

fn variants(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .child(Button::new("variant-primary").primary().label("Primary"))
        .child(Button::new("variant-default").label("Default"))
        .child(Button::new("variant-secondary").secondary().label("Secondary"))
        .child(Button::new("variant-outline").outline().label("Outline"))
        .child(Button::new("variant-ghost").ghost().label("Ghost"))
        .child(Button::new("variant-link").link().label("Link"))
        .child(Button::new("variant-danger").danger().label("Danger"))
        .child(Button::new("variant-warning").warning().label("Warning"))
        .child(Button::new("variant-success").success().label("Success"))
        .child(Button::new("variant-info").info().label("Info"))
        .into_any_element()
}

fn sizes(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .child(Button::new("size-xsmall").outline().xsmall().label("xsmall"))
        .child(Button::new("size-small").outline().small().label("small"))
        .child(Button::new("size-default").outline().label("default"))
        .child(Button::new("size-large").outline().large().label("large"))
        .into_any_element()
}

fn states(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .child(Button::new("state-disabled").primary().label("Disabled").disabled(true))
        .child(Button::new("state-loading").primary().label("Loading").loading(true))
        .child(Button::new("state-selected").outline().label("Selected").selected(true))
        .into_any_element()
}

fn icon_buttons(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    super::stack()
        .child(
            row()
                .child(Button::new("icon-ghost-xsmall").ghost().xsmall().icon(ui::mirai_icon("plus")))
                .child(Button::new("icon-ghost-small").ghost().small().icon(ui::mirai_icon("plus")))
                .child(Button::new("icon-ghost-default").ghost().icon(ui::mirai_icon("plus")))
                .child(Button::new("icon-ghost-large").ghost().large().icon(ui::mirai_icon("plus"))),
        )
        .child(
            row()
                .child(Button::new("icon-outline-xsmall").outline().xsmall().icon(ui::mirai_icon("trash")))
                .child(Button::new("icon-outline-small").outline().small().icon(ui::mirai_icon("trash")))
                .child(Button::new("icon-outline-default").outline().icon(ui::mirai_icon("trash")))
                .child(Button::new("icon-outline-large").outline().large().icon(ui::mirai_icon("trash"))),
        )
        .into_any_element()
}

fn label_with_icon(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .child(Button::new("with-icon-add").outline().icon(ui::mirai_icon("plus")).label("Add account"))
        .child(Button::new("with-icon-next").primary().label("Continue").icon(ui::mirai_icon("chevron-right")))
        .into_any_element()
}

fn header_actions(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .child(Button::new("header-refresh").small().outline().icon(ui::mirai_icon("refresh-cw")).label("Refresh quotas"))
        .child(Button::new("header-add").small().primary().icon(ui::mirai_icon("plus")).label("Add account"))
        .into_any_element()
}

fn dropdown_button(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    Button::new("dropdown-provider")
        .outline()
        .label("Provider")
        .dropdown_caret(true)
        .dropdown_menu(|menu, _, _| {
            ui::picker_menu(menu)
                .item(PopupMenuItem::new("All providers"))
                .item(PopupMenuItem::new("Codex").checked(true))
                .item(PopupMenuItem::new("Kiro"))
                .item(PopupMenuItem::new("Disabled").disabled(true))
        })
        .into_any_element()
}
