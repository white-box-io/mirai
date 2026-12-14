//! The theme picker and light/dark switch in the gallery header.

use crate::Gallery;
use gpui_kit::component::button::Button;
use gpui_kit::component::h_flex;
use gpui_kit::*;
use ui::kit::menu::{MenuItem, menu_body, menu_group_label, picker_surface};
use ui::kit::tokens::PickerDensity;

pub fn saved_theme_names() -> (String, String) {
    let preferences = agent::store::load_preferences();
    let dark_theme = if preferences.dark_theme_name.is_empty() { theme::DARK_THEME.to_string() } else { preferences.dark_theme_name };
    let light_theme = if preferences.light_theme_name.is_empty() { theme::LIGHT_THEME.to_string() } else { preferences.light_theme_name };
    (dark_theme, light_theme)
}

fn current_theme(gallery: &Gallery) -> String {
    if gallery.dark { gallery.dark_theme.clone() } else { gallery.light_theme.clone() }
}

pub fn theme_button(gallery: &Gallery, cx: &mut Context<Gallery>) -> Button {
    Button::new("theme-picker").outline().label(format!("Theme: {}", current_theme(gallery))).dropdown_caret(true).on_click(cx.listener(|gallery, _, _, cx| {
        gallery.theme_menu_open = !gallery.theme_menu_open;
        cx.notify();
    }))
}

pub fn mode_button(gallery: &Gallery, cx: &mut Context<Gallery>) -> Button {
    let label = if gallery.dark { "Light mode" } else { "Dark mode" };
    Button::new("switch-mode").outline().label(label).on_click(cx.listener(|gallery, _, _, cx| {
        gallery.dark = !gallery.dark;
        theme::set_dark(gallery.dark, cx);
        cx.notify();
    }))
}

fn choose_theme(gallery: &mut Gallery, name: &str, cx: &mut Context<Gallery>) {
    if gallery.dark {
        gallery.dark_theme = name.to_string();
    } else {
        gallery.light_theme = name.to_string();
    }
    theme::set_theme_names(&gallery.dark_theme, &gallery.light_theme, cx);
    theme::set_dark(gallery.dark, cx);
    gallery.theme_menu_open = false;
    cx.notify();
}

/// The open theme list, right-aligned under the header. None while closed.
pub fn theme_list(gallery: &Gallery, cx: &mut Context<Gallery>) -> Option<Div> {
    if !gallery.theme_menu_open {
        return None;
    }
    let current = current_theme(gallery);
    let density = PickerDensity::Normal;
    let group_label = if gallery.dark { "Dark themes" } else { "Light themes" };
    let mut body = menu_body(density).child(menu_group_label(group_label, density, cx));
    for name in theme::theme_names(gallery.dark, cx) {
        let chosen = name == current;
        let row = MenuItem::new(name.clone(), name.clone()).highlighted(chosen).render(density, cx);
        body = body.child(row.on_click(cx.listener(move |gallery, _, _, cx| choose_theme(gallery, &name, cx))));
    }
    let list = div().id("theme-list").max_h(px(420.)).overflow_y_scroll().child(body);
    Some(h_flex().w_full().justify_end().child(picker_surface(cx).w(px(280.)).child(list)))
}
