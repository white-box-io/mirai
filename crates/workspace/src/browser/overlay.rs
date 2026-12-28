//! Keeps popups, menus, tooltips and dialogs visible above the Browser pane.
//! The WebView2 is a native child window that always paints above GPUI. While an overlay covers the page,
//! the page is swapped for a picture of itself; when the overlay goes away the live page comes back.
//!
//! Where overlays are found: every popup, menu and tooltip records its area in `gpui_base::overlay`
//! (`Positioner`), dialogs and sheets come from the window state, and a last-painted sentinel reads both
//! once per frame. Only a change in that list reaches the window.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser_engine::{Area, BrowserEvent};

/// How long the live page stays up while the picture is being taken.
const CAPTURE_PATIENCE: Duration = Duration::from_millis(200);
/// A picture taken on mouse down this recently is still good enough to stand in for the page.
const WARM_SNAPSHOT_AGE: Duration = Duration::from_millis(1500);
/// One frame for the picture to paint under the live page before the live page hides.
const PAINT_BEFORE_HIDE: Duration = Duration::from_millis(24);

pub(crate) fn rgba_to_bgra(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
}

fn decode_snapshot(png_bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut buffer = image::load_from_memory(png_bytes).ok()?.to_rgba8();
    rgba_to_bgra(&mut buffer);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum OverlayPhase {
    #[default]
    Clear,
    /// An overlay covers the page; the picture is on its way.
    Capturing,
    /// The live page is hidden and the picture (or a placeholder) stands in.
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PhaseStep {
    Stay,
    StartCapture,
    Restore,
}

pub(crate) fn rects_intersect(first: Area, second: Area) -> bool {
    first.x < second.x + second.width && second.x < first.x + first.width && first.y < second.y + second.height && second.y < first.y + first.height
}

pub(crate) fn overlay_covers(page: Area, overlays: &[Area]) -> bool {
    overlays.iter().any(|overlay| rects_intersect(page, *overlay))
}

pub(crate) fn next_step(phase: OverlayPhase, covered: bool) -> PhaseStep {
    match (phase, covered) {
        (OverlayPhase::Clear, true) => PhaseStep::StartCapture,
        (OverlayPhase::Capturing | OverlayPhase::Hidden, false) => PhaseStep::Restore,
        _ => PhaseStep::Stay,
    }
}

fn area_of(rect: gpui_kit::base::overlay::OverlayRect) -> Area {
    Area { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
}

thread_local! {
    static LAST_REPORTED: RefCell<Vec<Area>> = const { RefCell::new(Vec::new()) };
    /// Mirai's own floating panels over the page this frame (address suggestions).
    static OWN_OVERLAYS: RefCell<Vec<Area>> = const { RefCell::new(Vec::new()) };
}

/// A zero-size probe inside a floating panel: records the panel's area so the live page steps aside.
pub(crate) fn overlay_probe() -> impl IntoElement {
    canvas(
        |bounds, _, _| {
            let area = Area { x: f32::from(bounds.origin.x), y: f32::from(bounds.origin.y), width: f32::from(bounds.size.width), height: f32::from(bounds.size.height) };
            OWN_OVERLAYS.with(|own| own.borrow_mut().push(area));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

fn frame_overlays(window: &mut Window, cx: &mut App) -> Vec<Area> {
    let mut overlays: Vec<Area> = gpui_kit::base::overlay::take_frame().into_iter().map(area_of).collect();
    overlays.extend(OWN_OVERLAYS.with(|own| std::mem::take(&mut *own.borrow_mut())));
    if window.has_active_dialog(cx) || window.has_active_sheet(cx) {
        let size = window.viewport_size();
        overlays.push(Area { x: 0., y: 0., width: f32::from(size.width), height: f32::from(size.height) });
    }
    overlays
}

fn report_frame(view: &WeakEntity<MiraiWindow>, window: &mut Window, cx: &mut App) {
    let overlays = frame_overlays(window, cx);
    let changed = LAST_REPORTED.with(|last| {
        let mut last = last.borrow_mut();
        let changed = *last != overlays;
        if changed {
            last.clone_from(&overlays);
        }
        changed
    });
    if !changed {
        return;
    }
    let view = view.clone();
    window.defer(cx, move |window, cx| {
        let _ = view.update(cx, |this, cx| {
            let covers: Vec<Bounds<Pixels>> = overlays.iter().map(|area| Bounds::new(point(px(area.x), px(area.y)), size(px(area.width), px(area.height)))).collect();
            let media_covers_changed = editor_pane::set_media_covers(window.window_handle().window_id(), covers.clone());
            let covers_changed = this.ext_host.update(cx, |host, _| host.set_covers(window.window_handle().window_id(), covers));
            if media_covers_changed || (covers_changed && this.all_ext_hosts().iter().any(|host| host.read(cx).has_webviews())) {
                cx.notify();
            }
            this.sync_browser_overlays(overlays, cx);
            for image in std::mem::take(&mut this.browser_shared.pending_image_drops) {
                let _ = window.drop_image(image);
            }
        });
    });
}

/// Paints after everything else (including popups and tooltips), so the frame's overlay list is complete.
pub(crate) fn sentinel(view: WeakEntity<MiraiWindow>) -> impl IntoElement {
    deferred(canvas(|_, _, _| {}, move |_, _, window, cx| report_frame(&view, window, cx)).absolute().size(px(0.))).with_priority(usize::MAX)
}

impl MiraiWindow {
    pub(crate) fn sync_browser_overlays(&mut self, overlays: Vec<Area>, cx: &mut Context<Self>) {
        self.browser_shared.overlays = overlays;
        let ids: Vec<u32> = self.browsers.keys().copied().collect();
        for id in ids {
            self.update_browser_overlay(id, cx);
        }
    }

    fn browser_is_covered(&self, id: u32) -> bool {
        let area = self.browsers.get(&id).and_then(|browser| browser.engine.as_ref()).and_then(|engine| engine.area());
        self.browser_may_show(id) && area.is_some_and(|area| overlay_covers(area, &self.browser_shared.overlays))
    }

    fn update_browser_overlay(&mut self, id: u32, cx: &mut Context<Self>) {
        let covered = self.browser_is_covered(id);
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        match next_step(browser.overlay, covered) {
            PhaseStep::Stay => {}
            PhaseStep::Restore => {
                browser.overlay = OverlayPhase::Clear;
                browser.overlay_timer = None;
                self.browser_shared.pending_image_drops.extend(browser.snapshot.take());
                cx.notify();
            }
            PhaseStep::StartCapture => {
                let warm = browser.warm_snapshot.take().filter(|(taken, _)| taken.elapsed() < WARM_SNAPSHOT_AGE);
                if let Some((_, picture)) = warm {
                    browser.overlay = OverlayPhase::Capturing;
                    self.browser_shared.pending_image_drops.extend(browser.snapshot.replace(picture));
                    browser.overlay_timer = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(PAINT_BEFORE_HIDE).await;
                        let _ = this.update(cx, |this, cx| this.hide_browser_for_overlay(id, cx));
                    }));
                    cx.notify();
                    return;
                }
                let Some(engine) = browser.engine.clone() else { return };
                browser.overlay = OverlayPhase::Capturing;
                self.browser_shared.pending_image_drops.extend(browser.snapshot.take());
                let events = browser.events.clone();
                engine.screenshot(None, move |png| {
                    let work = move |this: &mut MiraiWindow, _: &mut Window, cx: &mut Context<MiraiWindow>| this.finish_overlay_capture(id, png, cx);
                    let _ = events.unbounded_send(BrowserEvent::Run(Box::new(work)));
                });
                browser.overlay_timer = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(CAPTURE_PATIENCE).await;
                    let _ = this.update(cx, |this, cx| this.hide_browser_for_overlay(id, cx));
                }));
            }
        }
    }

    fn finish_overlay_capture(&mut self, id: u32, png: Result<Vec<u8>, String>, cx: &mut Context<Self>) {
        let Ok(bytes) = png else { return };
        cx.spawn(async move |this, cx| {
            let decoded = cx.background_executor().spawn(async move { decode_snapshot(&bytes) }).await;
            let _ = this.update(cx, |this, cx| this.store_snapshot_and_hide(id, decoded, cx));
        })
        .detach();
    }

    fn store_snapshot_and_hide(&mut self, id: u32, decoded: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if browser.overlay == OverlayPhase::Clear {
            return;
        }
        self.browser_shared.pending_image_drops.extend(std::mem::replace(&mut browser.snapshot, decoded));
        browser.overlay_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAINT_BEFORE_HIDE).await;
            let _ = this.update(cx, |this, cx| this.hide_browser_for_overlay(id, cx));
        }));
        cx.notify();
    }

    /// Takes a picture of the page as the mouse goes down on the browser frame, so a menu that opens on
    /// mouse up can swap the page for it at once instead of waiting for a fresh capture.
    pub(crate) fn prewarm_browser_snapshot(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get(&id).filter(|browser| browser.overlay == OverlayPhase::Clear) else { return };
        let (Some(engine), events) = (browser.engine.clone(), browser.events.clone()) else { return };
        engine.screenshot(None, move |png| {
            let work = move |this: &mut MiraiWindow, _: &mut Window, cx: &mut Context<MiraiWindow>| this.store_warm_snapshot(id, png, cx);
            let _ = events.unbounded_send(BrowserEvent::Run(Box::new(work)));
        });
        let _ = cx;
    }

    fn store_warm_snapshot(&mut self, id: u32, png: Result<Vec<u8>, String>, cx: &mut Context<Self>) {
        let Ok(bytes) = png else { return };
        cx.spawn(async move |this, cx| {
            let decoded = cx.background_executor().spawn(async move { decode_snapshot(&bytes) }).await;
            let _ = this.update(cx, |this, cx| {
                let Some(picture) = decoded else { return };
                let Some(browser) = this.browsers.get_mut(&id) else { return };
                if browser.overlay == OverlayPhase::Clear {
                    if let Some((_, old)) = browser.warm_snapshot.replace((std::time::Instant::now(), picture)) {
                        this.browser_shared.pending_image_drops.push(old);
                    }
                    return;
                }
                if browser.overlay == OverlayPhase::Capturing && browser.snapshot.is_none() {
                    browser.snapshot = Some(picture);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn hide_browser_for_overlay(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if browser.overlay != OverlayPhase::Capturing {
            return;
        }
        browser.overlay = OverlayPhase::Hidden;
        browser.overlay_timer = None;
        if let Some(engine) = &browser.engine {
            engine.set_visible(false);
        }
        cx.notify();
    }

    /// The stand-in for the live page while an overlay covers it: the last picture, or the page title.
    pub(crate) fn render_browser_stand_in(&self, id: u32, device_width: Option<f32>, cx: &App) -> Option<AnyElement> {
        let browser = self.browsers.get(&id).filter(|browser| browser.overlay == OverlayPhase::Hidden || (browser.overlay == OverlayPhase::Capturing && browser.snapshot.is_some()))?;
        let theme = cx.theme();
        let page = match &browser.snapshot {
            Some(snapshot) => img(snapshot.clone()).size_full().object_fit(ObjectFit::Fill).into_any_element(),
            None => {
                let title = browser.page_label().unwrap_or_else(|| "Page".to_string());
                div().size_full().flex().items_center().justify_center().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child(title).into_any_element()
            }
        };
        let page_box = div().h_full().w_full().when_some(device_width, |this, width| this.max_w(px(width))).child(page);
        Some(div().absolute().size_full().flex().flex_row().justify_center().bg(theme.muted).child(page_box).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, OverlayPhase, PhaseStep, next_step, overlay_covers, rects_intersect, rgba_to_bgra};

    #[::core::prelude::v1::test]
    fn rgba_swaps_to_bgra() {
        let mut pixels = [1, 2, 3, 4, 5, 6, 7, 8];
        rgba_to_bgra(&mut pixels);
        assert_eq!(pixels, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
        Area { x, y, width, height }
    }

    #[test]
    fn overlapping_rects_intersect() {
        assert!(rects_intersect(area(0., 0., 100., 100.), area(50., 50., 100., 100.)));
        assert!(rects_intersect(area(0., 0., 100., 100.), area(10., 10., 5., 5.)));
    }

    #[test]
    fn touching_or_separate_rects_do_not_intersect() {
        assert!(!rects_intersect(area(0., 0., 100., 100.), area(100., 0., 50., 50.)));
        assert!(!rects_intersect(area(0., 0., 100., 100.), area(0., 100., 50., 50.)));
        assert!(!rects_intersect(area(0., 0., 100., 100.), area(300., 300., 10., 10.)));
    }

    #[test]
    fn page_is_covered_when_any_overlay_touches_it() {
        let page = area(200., 40., 400., 300.);
        let menu_over_title_bar = area(180., 0., 200., 60.);
        let menu_elsewhere = area(0., 0., 100., 400.);
        assert!(overlay_covers(page, &[menu_elsewhere, menu_over_title_bar]));
        assert!(!overlay_covers(page, &[menu_elsewhere]));
        assert!(!overlay_covers(page, &[]));
    }

    #[test]
    fn phase_steps() {
        assert_eq!(next_step(OverlayPhase::Clear, true), PhaseStep::StartCapture);
        assert_eq!(next_step(OverlayPhase::Clear, false), PhaseStep::Stay);
        assert_eq!(next_step(OverlayPhase::Capturing, true), PhaseStep::Stay);
        assert_eq!(next_step(OverlayPhase::Hidden, true), PhaseStep::Stay);
        assert_eq!(next_step(OverlayPhase::Capturing, false), PhaseStep::Restore);
        assert_eq!(next_step(OverlayPhase::Hidden, false), PhaseStep::Restore);
    }
}
