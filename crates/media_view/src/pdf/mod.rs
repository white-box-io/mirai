//! Built-in PDF viewer backed by WebView2 (with fallback card when WebView2 is unavailable).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

use crate::image_preview::render_external_fallback;
use crate::toolbar::{format_file_size, render_toolbar};
use crate::view::MediaView;
use crate::webview::{MediaWebview, supported};

pub struct PdfState {
    path: PathBuf,
    size_bytes: u64,
    webview: Rc<RefCell<Option<MediaWebview>>>,
}

impl PdfState {
    pub fn new(path: PathBuf, window: &mut Window, _cx: &mut Context<MediaView>) -> Self {
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let webview = supported().then(|| MediaWebview::new_file_url(window, &path));
        Self { path, size_bytes, webview: Rc::new(RefCell::new(webview)) }
    }

    pub fn hide(&mut self) {
        if let Some(wv) = &*self.webview.borrow() {
            wv.hide();
        }
    }

    pub fn reload(&mut self) {
        if let Some(wv) = &*self.webview.borrow() {
            wv.reload();
        }
    }

    pub fn render(&self, cx: &mut Context<MediaView>) -> AnyElement {
        if self.webview.borrow().is_none() {
            return render_external_fallback(&self.path, "PDF", cx);
        }
        let subtitle = Some(format!("PDF \u{2022} {}", format_file_size(self.size_bytes)));
        let toolbar = render_toolbar(&self.path, subtitle, Vec::new(), cx);
        let wv_cell = self.webview.clone();
        let host = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if let Some(wv) = &*wv_cell.borrow() {
                    wv.place(window, bounds);
                }
            },
        )
        .flex_1()
        .min_h_0()
        .w_full();

        v_flex()
            .size_full()
            .min_h_0()
            .bg(cx.theme().background)
            .child(toolbar)
            .child(host)
            .into_any_element()
    }
}
