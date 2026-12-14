//! The older `ui::kit` pieces (Synara port) the app still uses: menu body, sidebar rows, skeleton, surfaces.

use super::stack;
use crate::catalog::{Piece, Shared};
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ui::kit::card::{card_surface, inset_surface};
use ui::kit::menu::{MenuItem, menu_body, menu_group_label, menu_separator, picker_surface};
use ui::kit::sidebar::{SidebarRowSize, sidebar_row, sidebar_section_label};
use ui::kit::skeleton::skeleton;
use ui::kit::tokens::PickerDensity;

const GROUP: &str = "Old kit";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Skeleton", GROUP, "Loading lines.", loading).search_words("loading placeholder"),
        Piece::new("Menu", GROUP, "Picker menu with group, icons, shortcut.", menu).search_words("menu picker popup"),
        Piece::new("Sidebar rows", GROUP, "Section label, idle, active, small.", sidebar_rows).search_words("sidebar nav"),
        Piece::new("Surfaces", GROUP, "card_surface and inset_surface.", surfaces).search_words("card inset surface"),
    ]
}








fn menu(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let density = PickerDensity::Normal;
    let body = menu_body(density)
        .child(menu_group_label("Git actions", density, cx))
        .child(MenuItem::new("kit-menu-commit", "Commit").icon(ui::mirai_icon("check")).shortcut("Ctrl K").render(density, cx))
        .child(MenuItem::new("kit-menu-push", "Push").icon(ui::mirai_icon("arrow-up")).highlighted(true).render(density, cx))
        .child(MenuItem::new("kit-menu-more", "More").submenu().render(density, cx))
        .child(menu_separator(density, cx))
        .child(MenuItem::new("kit-menu-delete", "Delete branch").destructive().render(density, cx));
    picker_surface(cx).w(px(240.)).child(body).into_any_element()
}

fn sidebar_rows(_: &Shared, window: &mut Window, cx: &mut App) -> AnyElement {
    v_flex()
        .w(px(260.))
        .gap_px()
        .child(sidebar_section_label("Threads", cx))
        .child(sidebar_row("kit-sb-idle", SidebarRowSize::Default, false, window, cx).child("Idle row (hover me)"))
        .child(sidebar_row("kit-sb-active", SidebarRowSize::Default, true, window, cx).child("Active row"))
        .child(sidebar_row("kit-sb-small", SidebarRowSize::Small, false, window, cx).child("Small row"))
        .into_any_element()
}


fn loading(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    stack()
        .child(skeleton("kit-skeleton-long", px(220.), px(14.), cx))
        .child(skeleton("kit-skeleton-short", px(150.), px(14.), cx))
        .into_any_element()
}

fn surfaces(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    stack()
        .w_full()
        .child(card_surface(cx).w_full().p_3().child("Card surface"))
        .child(inset_surface(cx).w_full().p_3().child("Inset surface"))
        .into_any_element()
}

