//! The paper picture: the same SVG as the exports, drawn by resvg off the UI thread.

use std::sync::Arc;

use gpui_kit::*;

use super::QrStudioView;

#[derive(Default)]
pub(super) struct Preview {
    pub image: Option<Arc<RenderImage>>,
    shown_version: u64,
    shown_width: u32,
    busy: bool,
    /// Old pictures waiting for `Window::drop_image` to free their GPU copy.
    retired: Vec<Arc<RenderImage>>,
    pub error: Option<String>,
}

fn to_render_image(width: u32, height: u32, mut pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

impl QrStudioView {
    /// Starts a new picture when the design or the size on screen changed. One at a time; the latest wins.
    pub(super) fn ensure_preview(&mut self, width_px: u32, window: &mut Window, cx: &mut Context<Self>) {
        for old in self.preview.retired.drain(..) {
            let _ = window.drop_image(old);
        }
        if self.preview.busy || (self.preview.shown_version == self.version && self.preview.shown_width == width_px) {
            return;
        }
        self.preview.busy = true;
        let (document, version) = (self.document.clone(), self.version);
        cx.spawn(async move |this, cx| {
            let drawing = cx.background_executor().spawn(async move { qr_studio::export::preview_rgba(&document, 0, width_px).map(|(width, height, pixels)| to_render_image(width, height, pixels)) });
            let result = drawing.await;
            let _ = this.update(cx, |this, cx| {
                this.preview.busy = false;
                this.preview.shown_version = version;
                this.preview.shown_width = width_px;
                match result {
                    Ok(Some(image)) => {
                        if let Some(old) = this.preview.image.replace(image) {
                            this.preview.retired.push(old);
                        }
                        this.preview.error = None;
                    }
                    Ok(None) => this.preview.error = Some("Could not show the preview".into()),
                    Err(message) => this.preview.error = Some(message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn load_fonts(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let names = cx.background_executor().spawn(async { qr_studio::fonts::family_names() }).await;
            let _ = this.update(cx, |this, cx| {
                this.fonts = Arc::new(names);
                cx.notify();
            });
        })
        .detach();
    }
}
