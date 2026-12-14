//! Page background: colour, gradient, or a picture with a fit rule.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Sizable as _, v_flex};
use gpui_kit::*;
use qr_studio::document::{BackgroundImage, ImageFit};

use super::widgets::{PAGE_SWATCHES, chip, chip_row, section};
use crate::qr_page::QrStudioView;
use crate::qr_page::fields::Field;

const FITS: [ImageFit; 3] = [ImageFit::Cover, ImageFit::Contain, ImageFit::Stretch];

impl QrStudioView {
    pub(super) fn render_background_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let background = self.document.background.clone();
        let gradient = background.gradient_to.is_some();
        let mut column = v_flex().gap_2().child(self.colour_row("qr-page-colour", Field::PageHex, PAGE_SWATCHES, cx));
        column = column.child(chip_row().child(chip("qr-page-gradient", "Gradient", gradient).on_click(cx.listener(move |this, _, window, cx| {
            this.edit(cx, move |document| document.background.gradient_to = (!gradient).then(|| "#E5E7EB".to_string()));
            this.sync_fields(window, cx);
        }))));
        if gradient {
            column = column.child(self.colour_row("qr-page-colour-2", Field::PageHexSecond, PAGE_SWATCHES, cx));
        }
        let mut picture_row = chip_row().child(Button::new("qr-bg-upload").outline().xsmall().label(if background.image.is_some() { "Replace image" } else { "Upload image" }).on_click(cx.listener(|this, _, window, cx| {
            this.pick_picture(window, cx, |this, path, _, cx| {
                let fit = this.document.background.image.as_ref().map(|image| image.fit).unwrap_or(ImageFit::Cover);
                this.edit(cx, move |document| document.background.image = Some(BackgroundImage { path, fit }));
            })
        })));
        if background.image.is_some() {
            picture_row = picture_row.child(Button::new("qr-bg-remove").ghost().xsmall().label("Remove").on_click(cx.listener(|this, _, _, cx| this.edit(cx, |document| document.background.image = None))));
        }
        column = column.child(picture_row);
        if let Some(image) = &background.image {
            let mut fits = chip_row();
            for fit in FITS {
                fits = fits.child(chip(format!("qr-bg-fit-{}", fit.label()), fit.label(), image.fit == fit).on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, move |document| {
                        if let Some(image) = &mut document.background.image {
                            image.fit = fit;
                        }
                    })
                })));
            }
            column = column.child(fits);
        }
        section("Background", cx).child(column)
    }
}
