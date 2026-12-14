//! The Templates dropdown: my designs, the built-in templates, and saving.

use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;
use qr_studio::document::Document;
use qr_studio::page::{Orientation, PaperSize};
use qr_studio::store::{Kind, Store, ago_label, now_secs};

use super::QrStudioView;

/// "A5 landscape", "A4", or "85 × 55 mm" for custom paper.
fn page_short(document: &Document) -> String {
    let page = &document.page;
    if page.size == PaperSize::Custom {
        return page.label();
    }
    if page.orientation == Orientation::Landscape { format!("{} landscape", page.size.label()) } else { page.size.label().to_string() }
}

impl QrStudioView {
    pub(super) fn render_templates_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        Button::new("qr-templates").outline().label("Templates").dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let store = Store::standard();
            let mut menu = menu.min_w(px(300.)).max_h(theme::sizes::MENU_MAX_HEIGHT).scrollable(true).label("MY DESIGNS");
            let designs = store.list(Kind::Design);
            if designs.is_empty() {
                menu = menu.label("No saved designs yet");
            }
            let now = now_secs();
            for design in designs {
                let (view, id) = (view.clone(), design.id.clone());
                let text = format!("{}  ·  {}  ·  {}", design.name, design.page_label, ago_label(now, design.modified_secs));
                menu = menu.item(PopupMenuItem::new(text).on_click(move |_, window, cx| view.update(cx, |this, cx| this.open_saved(Kind::Design, &id, window, cx))));
            }
            menu = menu.separator().label("TEMPLATES");
            for template in qr_studio::templates::builtin() {
                let view = view.clone();
                let text = format!("{}  ·  {}", template.name, page_short(&template.document));
                let (name, document) = (template.name, template.document);
                menu = menu.item(PopupMenuItem::new(text).on_click(move |_, window, cx| {
                    let document = document.clone();
                    view.update(cx, |this, cx| this.start_from(name, document, window, cx))
                }));
            }
            for saved in store.list(Kind::Template) {
                let (view, id) = (view.clone(), saved.id.clone());
                let text = format!("{}  ·  {}", saved.name, saved.page_label);
                menu = menu.item(PopupMenuItem::new(text).on_click(move |_, window, cx| view.update(cx, |this, cx| this.open_saved(Kind::Template, &id, window, cx))));
            }
            let (template_view, design_view) = (view.clone(), view.clone());
            menu.separator()
                .item(PopupMenuItem::new("Save current as template").on_click(move |_, window, cx| template_view.update(cx, |this, cx| this.ask_name(Kind::Template, window, cx))))
                .item(PopupMenuItem::new("Save design").on_click(move |_, window, cx| design_view.update(cx, |this, cx| this.save_design(window, cx))))
        })
    }
}
