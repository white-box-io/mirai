//! The selected item: its own controls, depending on what it is.

use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use qr_studio::document::{FontWeight, ImageFit, Layer, LayerKind, ShapeKind, TextAlign};
use ui::{segment, segmented};

use super::widgets::{PAGE_SWATCHES, SWATCHES, chip, chip_row, section};
use crate::qr_page::QrStudioView;
use crate::qr_page::fields::Field;

impl QrStudioView {
    pub(super) fn render_selected_section(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let layer = self.selected.and_then(|id| self.document.layer(id))?.clone();
        let body = match &layer.kind {
            LayerKind::Text(_) => self.text_controls(&layer, cx).into_any_element(),
            LayerKind::Image(_) => self.image_controls(&layer, cx).into_any_element(),
            LayerKind::Shape(_) => self.shape_controls(&layer, cx).into_any_element(),
            LayerKind::Qr(_) => self.labelled_input("Size (mm)", Field::QrSize, cx).into_any_element(),
        };
        let actions = h_flex()
            .gap_1()
            .child(Button::new("qr-duplicate").outline().xsmall().label("Duplicate").on_click(cx.listener(|this, _, window, cx| this.duplicate_selected(window, cx))))
            .child(Button::new("qr-delete").outline().xsmall().label("Delete").on_click(cx.listener(|this, _, window, cx| this.delete_selected(window, cx))));
        Some(section(&format!("Selected · {}", layer.kind.type_label()), cx).child(body).child(actions))
    }

    fn text_controls(&self, layer: &Layer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let LayerKind::Text(text) = &layer.kind else { return div().into_any_element() };
        let id = layer.id;
        let mut weights = segmented(cx);
        for (index, (label, weight)) in [("Regular", FontWeight::Regular), ("Medium", FontWeight::Medium), ("Bold", FontWeight::Bold)].into_iter().enumerate() {
            weights = weights.child(segment(format!("qr-weight-{label}"), label, text.weight == weight, index == 0, cx).on_click(cx.listener(move |this, _, _, cx| this.update_text(id, cx, move |text| text.weight = weight))));
        }
        let mut aligns = segmented(cx);
        for (index, (label, align)) in [("Left", TextAlign::Left), ("Center", TextAlign::Center), ("Right", TextAlign::Right)].into_iter().enumerate() {
            aligns = aligns.child(segment(format!("qr-align-{label}"), label, text.align == align, index == 0, cx).on_click(cx.listener(move |this, _, _, cx| this.update_text(id, cx, move |text| text.align = align))));
        }
        v_flex()
            .gap_2()
            .child(self.labelled_input("Text", Field::LayerText, cx))
            .child(self.font_picker(&text.family, id, cx))
            .child(self.labelled_input("Size (pt)", Field::TextSize, cx))
            .child(weights)
            .child(aligns)
            .child(self.colour_row("qr-text-colour", Field::TextHex, SWATCHES, cx))
            .into_any_element()
    }

    fn update_text(&mut self, id: u64, cx: &mut Context<Self>, change: impl FnOnce(&mut qr_studio::document::TextLayer)) {
        self.edit(cx, move |document| {
            if let Some(LayerKind::Text(text)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                change(text);
            }
        });
    }

    fn font_picker(&self, current: &str, id: u64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let fonts = self.fonts.clone();
        let selected = current.to_string();
        Button::new("qr-font").outline().small().w_full().label(current.to_string()).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu);
            for family in fonts.iter() {
                let (view, name) = (view.clone(), family.clone());
                menu = menu.item(PopupMenuItem::new(family.clone()).checked(*family == selected).on_click(move |_, _, cx| view.update(cx, |this, cx| this.update_text(id, cx, |text| text.family = name.clone()))));
            }
            menu
        })
    }

    fn image_controls(&self, layer: &Layer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let LayerKind::Image(picture) = &layer.kind else { return div().into_any_element() };
        let id = layer.id;
        let mut fits = chip_row();
        for fit in [ImageFit::Cover, ImageFit::Contain] {
            fits = fits.child(chip(format!("qr-image-fit-{}", fit.label()), fit.label(), picture.fit == fit).on_click(cx.listener(move |this, _, _, cx| this.update_image(id, cx, move |image| image.fit = fit))));
        }
        v_flex()
            .gap_2()
            .child(fits)
            .child(self.labelled_input("Opacity %", Field::ImageOpacity, cx))
            .child(Button::new("qr-image-replace").outline().xsmall().label("Replace image").on_click(cx.listener(move |this, _, window, cx| {
                this.pick_picture(window, cx, move |this, path, _, cx| this.update_image(id, cx, move |image| image.path = path))
            })))
            .into_any_element()
    }

    fn update_image(&mut self, id: u64, cx: &mut Context<Self>, change: impl FnOnce(&mut qr_studio::document::ImageLayer)) {
        self.edit(cx, move |document| {
            if let Some(LayerKind::Image(image)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                change(image);
            }
        });
    }

    fn shape_controls(&self, layer: &Layer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let LayerKind::Shape(shape) = &layer.kind else { return div().into_any_element() };
        let muted = cx.theme().muted_foreground;
        let column = v_flex()
            .gap_2()
            .child(div().text_xs().text_color(muted).child("Fill"))
            .child(self.colour_row("qr-shape-fill", Field::ShapeFill, PAGE_SWATCHES, cx))
            .child(div().text_xs().text_color(muted).child("Stroke"))
            .child(self.colour_row("qr-shape-stroke", Field::ShapeStroke, SWATCHES, cx))
            .child(self.labelled_input("Width (mm)", Field::ShapeStrokeWidth, cx));
        if shape.kind == ShapeKind::Rectangle { column.child(self.labelled_input("Radius (mm)", Field::ShapeRadius, cx)).into_any_element() } else { column.into_any_element() }
    }
}
