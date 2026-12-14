//! Add to page: text, image, a logo inside the QR, shapes.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::Sizable as _;
use gpui_kit::*;
use qr_studio::document::{Frame, ImageFit, ImageLayer, LayerKind, QrLogo, ShapeKind};

use super::widgets::{chip, chip_row, section};
use crate::qr_page::QrStudioView;

const LOGO_SIZES: [(&str, f32); 3] = [("Small", 0.16), ("Medium", 0.22), ("Large", 0.3)];

impl QrStudioView {
    pub(super) fn render_add_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let shape_menu = Button::new("qr-add-shape").outline().xsmall().label("Shape").dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = menu;
            for (label, kind) in [("Rectangle", ShapeKind::Rectangle), ("Line", ShapeKind::Line), ("Circle", ShapeKind::Circle)] {
                let view = view.clone();
                menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| this.add_shape(kind, window, cx))));
            }
            menu
        });
        let buttons = chip_row()
            .child(Button::new("qr-add-text").outline().xsmall().label("Text").on_click(cx.listener(|this, _, window, cx| this.add_text(window, cx))))
            .child(Button::new("qr-add-image").outline().xsmall().label("Image").on_click(cx.listener(|this, _, window, cx| this.pick_picture(window, cx, |this, path, window, cx| this.add_picture(path, window, cx)))))
            .child(Button::new("qr-add-logo").outline().xsmall().label("Logo in QR").on_click(cx.listener(|this, _, window, cx| this.pick_picture(window, cx, |this, path, _, cx| this.set_logo(Some(path), cx)))))
            .child(Button::new("qr-add-qr").outline().xsmall().label("Another QR").on_click(cx.listener(|this, _, window, cx| this.add_qr(window, cx))))
            .child(shape_menu);
        section("Add to page", cx).child(buttons).children(self.logo_row(cx))
    }

    fn logo_row(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let scale = self.qr_target().and_then(|id| self.document.layer(id)).and_then(|layer| match &layer.kind {
            LayerKind::Qr(qr) => qr.logo.as_ref().map(|logo| logo.scale),
            _ => None,
        })?;
        let mut row = chip_row();
        for (label, size) in LOGO_SIZES {
            row = row.child(chip(format!("qr-logo-{label}"), label, (scale - size).abs() < 0.01).on_click(cx.listener(move |this, _, _, cx| this.set_logo_scale(size, cx))));
        }
        Some(row.child(Button::new("qr-logo-remove").ghost().xsmall().label("Remove logo").on_click(cx.listener(|this, _, _, cx| this.set_logo(None, cx)))))
    }

    fn add_picture(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let (design_width, design_height) = self.document.design_size();
        let (width, height) = image::image_dimensions(&path).map(|(width, height)| (width as f32, height as f32)).unwrap_or((1.0, 1.0));
        let box_width = design_width * 0.5;
        let box_height = (box_width * height / width).min(design_height * 0.8);
        let frame = Frame::new((design_width - box_width) / 2.0, (design_height - box_height) / 2.0, box_width, box_height);
        self.add_layer(LayerKind::Image(ImageLayer { path, fit: ImageFit::Contain, opacity: 1.0 }), frame, window, cx);
    }

    /// A logo clears the modules behind it and forces error correction High (see the scan check).
    fn set_logo(&mut self, path: Option<String>, cx: &mut Context<Self>) {
        let Some(id) = self.qr_target() else { return };
        self.edit(cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                qr.logo = path.map(|path| QrLogo { path, scale: 0.22 });
            }
        });
    }

    fn set_logo_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        let Some(id) = self.qr_target() else { return };
        self.edit(cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                if let Some(logo) = &mut qr.logo {
                    logo.scale = scale;
                }
            }
        });
    }
}
