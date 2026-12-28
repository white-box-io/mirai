//! Interactive image & SVG viewer with fit/100%, zoom, drag-to-pan, and checkerboard background.

pub mod decode;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::toolbar::{format_file_size, render_toolbar};
use crate::view::{MediaEvent, MediaView};
use decode::LoadedImage;

const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 16.0;
const ZOOM_STEP: f32 = 1.25;
const CHECKER_TILE: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomMode {
    Fit,
    Manual(f32),
}

pub struct ImageState {
    path: PathBuf,
    is_svg: bool,
    loaded: Option<Result<LoadedImage, String>>,
    zoom: ZoomMode,
    pan: Point<f32>,
    dragging: Option<(Point<Pixels>, Point<f32>)>,
    checkerboard: bool,
    viewport_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl ImageState {
    pub fn new(path: PathBuf, is_svg: bool, window: &mut Window, cx: &mut Context<MediaView>) -> Self {
        let mut state = Self {
            path,
            is_svg,
            loaded: None,
            zoom: ZoomMode::Fit,
            pan: Point::default(),
            dragging: None,
            checkerboard: true,
            viewport_bounds: Rc::new(Cell::new(Bounds::default())),
        };
        state.spawn_load(window, cx);
        state
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<MediaView>) {
        crate::cache::invalidate_path(&self.path);
        self.loaded = None;
        self.spawn_load(window, cx);
    }

    fn spawn_load(&mut self, window: &mut Window, cx: &mut Context<MediaView>) {
        let path = self.path.clone();
        let is_svg = self.is_svg;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_spawn(async move { decode::load_image(&path, is_svg) }).await;
            let _ = this.update(cx, |view, cx| {
                view.set_image_loaded(result);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_loaded(&mut self, result: Result<LoadedImage, String>) {
        self.loaded = Some(result);
    }

    fn natural_size(&self) -> (f32, f32) {
        if let Some(Ok(loaded)) = &self.loaded
            && let Some((w, h)) = loaded.dimensions
            && w > 0
            && h > 0
        {
            return (w as f32, h as f32);
        }
        (400.0, 300.0)
    }

    fn fit_scale(&self) -> f32 {
        let bounds = self.viewport_bounds.get();
        let avail_w = (f32::from(bounds.size.width) - 48.0).max(120.0);
        let avail_h = (f32::from(bounds.size.height) - 48.0).max(120.0);
        let (nat_w, nat_h) = self.natural_size();
        (avail_w / nat_w).min(avail_h / nat_h).min(1.0).max(MIN_ZOOM)
    }

    fn effective_zoom(&self) -> f32 {
        match self.zoom {
            ZoomMode::Fit => self.fit_scale(),
            ZoomMode::Manual(scale) => scale,
        }
    }

    fn zoom_by(&mut self, factor: f32) {
        let current = self.effective_zoom();
        let next = (current * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = ZoomMode::Manual(next);
    }

    fn reset_fit(&mut self) {
        self.zoom = ZoomMode::Fit;
        self.pan = Point::default();
    }

    fn set_actual_size(&mut self) {
        self.zoom = ZoomMode::Manual(1.0);
        self.pan = Point::default();
    }

    pub fn render(&self, window: &mut Window, cx: &mut Context<MediaView>) -> AnyElement {
        let subtitle = self.subtitle();
        let controls = self.toolbar_controls(cx);
        let toolbar = render_toolbar(&self.path, subtitle, controls, cx);
        let body = self.render_canvas(window, cx);
        v_flex().size_full().min_h_0().bg(cx.theme().background).child(toolbar).child(body).into_any_element()
    }

    fn subtitle(&self) -> Option<String> {
        let loaded = self.loaded.as_ref()?.as_ref().ok()?;
        let mut parts = Vec::new();
        parts.push(loaded.format_name.to_string());
        if let Some((w, h)) = loaded.dimensions {
            parts.push(format!("{w}\u{d7}{h}"));
        }
        parts.push(format_file_size(loaded.size_bytes));
        if loaded.downscaled {
            parts.push("Scaled for display".to_string());
        }
        Some(parts.join(" \u{2022} "))
    }

    fn toolbar_controls(&self, cx: &mut Context<MediaView>) -> Vec<AnyElement> {
        let zoom_pct = (self.effective_zoom() * 100.0).round() as u32;
        let is_fit = matches!(self.zoom, ZoomMode::Fit);
        let is_actual = matches!(self.zoom, ZoomMode::Manual(scale) if (scale - 1.0).abs() < 0.01);
        let mut controls = vec![
            Button::new("img-zoom-out")
                .ghost()
                .small()
                .icon(ui::mirai_icon("minus").size(ui::kit::tokens::ICON_14))
                .tooltip("Zoom out")
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(img) = view.as_image_mut() {
                        img.zoom_by(1.0 / ZOOM_STEP);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            div().min_w(px(44.)).text_center().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(format!("{zoom_pct}%")).into_any_element(),
            Button::new("img-zoom-in")
                .ghost()
                .small()
                .icon(ui::mirai_icon("plus").size(ui::kit::tokens::ICON_14))
                .tooltip("Zoom in")
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(img) = view.as_image_mut() {
                        img.zoom_by(ZOOM_STEP);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            Button::new("img-zoom-fit")
                .ghost()
                .small()
                .selected(is_fit)
                .label("Fit")
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(img) = view.as_image_mut() {
                        img.reset_fit();
                        cx.notify();
                    }
                }))
                .into_any_element(),
            Button::new("img-zoom-100")
                .ghost()
                .small()
                .selected(is_actual)
                .label("100%")
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(img) = view.as_image_mut() {
                        img.set_actual_size();
                        cx.notify();
                    }
                }))
                .into_any_element(),
            Button::new("img-checker")
                .ghost()
                .small()
                .selected(self.checkerboard)
                .icon(ui::mirai_icon("layout").size(ui::kit::tokens::ICON_14))
                .tooltip("Toggle transparency grid")
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(img) = view.as_image_mut() {
                        img.checkerboard = !img.checkerboard;
                        cx.notify();
                    }
                }))
                .into_any_element(),
        ];
        if self.is_svg {
            let path = self.path.clone();
            controls.push(
                Button::new("svg-edit-source")
                    .ghost()
                    .small()
                    .icon(ui::mirai_icon("code").size(ui::kit::tokens::ICON_14))
                    .label("Source")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(MediaEvent::OpenAsText(path.clone()));
                    }))
                    .into_any_element(),
            );
        }
        controls
    }

    fn render_canvas(&self, window: &mut Window, cx: &mut Context<MediaView>) -> AnyElement {
        let theme = cx.theme();
        match &self.loaded {
            None => v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_2()
                .child(ui::spinner(theme.ring))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Loading image\u{2026}"))
                .into_any_element(),
            Some(Err(error)) => v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_2()
                .p_6()
                .child(ui::mirai_icon("image").size(px(32.)).text_color(theme.muted_foreground))
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.foreground).child("Failed to load image"))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(error.clone()))
                .into_any_element(),
            Some(Ok(loaded)) => self.render_loaded_image(loaded, window, cx),
        }
    }

    fn render_loaded_image(&self, loaded: &LoadedImage, _window: &mut Window, cx: &mut Context<MediaView>) -> AnyElement {
        let (nat_w, nat_h) = self.natural_size();
        let zoom = self.effective_zoom();
        let draw_w = (nat_w * zoom).max(1.0);
        let draw_h = (nat_h * zoom).max(1.0);

        let image_el = if let Some(render) = &loaded.render {
            img(render.clone()).w(px(draw_w)).h(px(draw_h)).object_fit(ObjectFit::Contain).into_any_element()
        } else {
            img(self.path.clone()).w(px(draw_w)).h(px(draw_h)).object_fit(ObjectFit::Contain).into_any_element()
        };

        let checkerboard = self.checkerboard;
        let bg_a = cx.theme().secondary;
        let bg_b = cx.theme().background;
        let frame = div()
            .relative()
            .w(px(draw_w))
            .h(px(draw_h))
            .ml(px(self.pan.x))
            .mt(px(self.pan.y))
            .border_1()
            .border_color(cx.theme().border)
            .when(checkerboard, |box_el| {
                box_el.child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| draw_checkerboard(bounds, bg_a, bg_b, window),
                    )
                    .absolute()
                    .size_full(),
                )
            })
            .child(image_el);

        let bounds_cell = self.viewport_bounds.clone();
        let is_fit = matches!(self.zoom, ZoomMode::Fit);
        let view_handle = cx.weak_entity();
        let probe = canvas(
            move |bounds, window, cx| {
                let prev = bounds_cell.get();
                bounds_cell.set(bounds);
                if is_fit && prev.size != bounds.size && bounds.size.width > px(1.) {
                    let view_handle = view_handle.clone();
                    window.defer(cx, move |_, cx| {
                        let _ = view_handle.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        div()
            .id("media-image-viewport")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .cursor_grab()
            .on_scroll(cx.listener(|view, event: &ScrollEvent, window, cx| {
                let Some(img) = view.as_image_mut() else { return };
                let delta = f32::from(event.delta.pixel_delta(window.line_height()).y);
                if delta.abs() > 0.1 {
                    let factor = if delta > 0.0 { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
                    img.zoom_by(factor);
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|view, event: &MouseDownEvent, _, _| {
                if let Some(img) = view.as_image_mut() {
                    img.dragging = Some((event.position, img.pan));
                }
            }))
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, _, cx| {
                let Some(img) = view.as_image_mut() else { return };
                if let Some((start, origin_pan)) = img.dragging {
                    if !event.dragging() {
                        img.dragging = None;
                        return;
                    }
                    let dx = f32::from(event.position.x - start.x);
                    let dy = f32::from(event.position.y - start.y);
                    img.pan = point(origin_pan.x + dx, origin_pan.y + dy);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|view, _, _, _| {
                if let Some(img) = view.as_image_mut() {
                    img.dragging = None;
                }
            }))
            .child(probe)
            .child(frame)
            .into_any_element()
    }
}

fn draw_checkerboard(bounds: Bounds<Pixels>, even: Hsla, odd: Hsla, window: &mut Window) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    window.paint_quad(fill(bounds, odd));
    let cols = (w / CHECKER_TILE).ceil() as usize;
    let rows = (h / CHECKER_TILE).ceil() as usize;
    // Cap tile count on extreme zoom so the checkerboard stays instantaneous.
    if cols.saturating_mul(rows) > 4000 {
        return;
    }
    for row in 0..rows {
        for col in 0..cols {
            if (row + col) % 2 == 0 {
                let x = f32::from(bounds.origin.x) + col as f32 * CHECKER_TILE;
                let y = f32::from(bounds.origin.y) + row as f32 * CHECKER_TILE;
                let tile_w = CHECKER_TILE.min(f32::from(bounds.right()) - x);
                let tile_h = CHECKER_TILE.min(f32::from(bounds.bottom()) - y);
                if tile_w > 0.0 && tile_h > 0.0 {
                    window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(tile_w), px(tile_h))), even));
                }
            }
        }
    }
}

pub fn render_external_fallback(path: &Path, kind_label: &str, cx: &App) -> AnyElement {
    let toolbar = render_toolbar(path, Some(kind_label.to_string()), Vec::new(), cx);
    let external_path = path.to_path_buf();
    let body = v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_3()
        .child(ui::mirai_icon("file").size(px(40.)).text_color(cx.theme().muted_foreground))
        .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().foreground).child(format!("{kind_label} preview pending")))
        .child(Button::new("fallback-open").primary().label("Open in default app").on_click(move |_, _, _| crate::open_in_default_program(&external_path)));
    v_flex().size_full().bg(cx.theme().background).child(toolbar).child(body).into_any_element()
}
