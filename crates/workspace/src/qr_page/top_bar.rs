//! The bar above the paper: templates, undo and redo, page size, zoom, and the export buttons.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex};
use gpui_kit::*;

use super::QrStudioView;
use super::actions::Export;

const ZOOM_STEPS: [u32; 5] = [50, 75, 100, 150, 200];

impl QrStudioView {
    pub(super) fn render_top_bar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let can_undo = self.history.can_undo();
        let can_redo = self.history.can_redo();
        let marks = self.document.print_marks;
        h_flex()
            .flex_none()
            .h(px(44.))
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(self.render_templates_button(cx))
            .child(Button::new("qr-undo").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("undo")).tooltip("Undo (Ctrl+Z)").disabled(!can_undo).on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))))
            .child(Button::new("qr-redo").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("redo")).tooltip("Redo (Ctrl+Y)").disabled(!can_redo).on_click(cx.listener(|this, _, window, cx| this.redo(window, cx))))
            .child(div().flex_1())
            .child(div().text_sm().text_color(theme.muted_foreground).child(self.document.page.label()))
            .child(self.render_zoom_button(cx))
            .child(Button::new("qr-marks").ghost().label("Print marks").tooltip("3 mm bleed and crop marks in PNG, PDF and print").selected(marks).on_click(cx.listener(|this, _, _, cx| this.edit(cx, |document| document.print_marks = !document.print_marks))))
            .child(Button::new("qr-save-design").outline().label("Save design").on_click(cx.listener(|this, _, window, cx| this.save_design(window, cx))))
            .child(Button::new("qr-png").outline().label("PNG").on_click(cx.listener(|this, _, window, cx| this.export_to_file(Export::Png, window, cx))))
            .child(Button::new("qr-print").outline().label("Print").on_click(cx.listener(|this, _, window, cx| this.print_document(window, cx))))
            .child(Button::new("qr-pdf").primary().label("Save as PDF").on_click(cx.listener(|this, _, window, cx| this.export_to_file(Export::Pdf, window, cx))))
    }

    fn render_zoom_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let percent = (self.px_per_mm * 25.4 / 96.0 * 100.0).round() as u32;
        let view = cx.entity();
        let fitted = self.zoom.is_none();
        Button::new("qr-zoom").ghost().label(format!("{percent}%")).dropdown_caret(true).tooltip("Zoom").dropdown_menu(move |menu, _, _| {
            let mut menu = menu.min_w(theme::sizes::MENU_MIN_WIDTH);
            let fit_view = view.clone();
            menu = menu.item(PopupMenuItem::new("Fit to window").checked(fitted).on_click(move |_, _, cx| fit_view.update(cx, |this, cx| this.set_zoom(None, cx))));
            for step in ZOOM_STEPS {
                let step_view = view.clone();
                menu = menu.item(PopupMenuItem::new(format!("{step}%")).on_click(move |_, _, cx| step_view.update(cx, |this, cx| this.set_zoom(Some(step as f32 / 100.0), cx))));
            }
            menu
        })
    }

    fn set_zoom(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        self.zoom = zoom;
        cx.notify();
    }
}
