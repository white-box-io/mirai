//! The History tab's changed-files card: drag its top edge to change the height.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::GitPanel;

const DEFAULT_CARD_HEIGHT: f32 = 220.;
const MIN_CARD_HEIGHT: f32 = 80.;
const MAX_CARD_SHARE: f32 = 0.7;

static CARD_HEIGHT: AtomicU32 = AtomicU32::new(0);
static VIEW_TOP: AtomicU32 = AtomicU32::new(0);
static VIEW_HEIGHT: AtomicU32 = AtomicU32::new(0);
static DRAGGING: AtomicBool = AtomicBool::new(false);

pub(crate) fn card_height() -> Pixels {
    let saved = f32::from_bits(CARD_HEIGHT.load(Ordering::Relaxed));
    if saved > 0. {
        return px(saved);
    }
    let from_preferences = agent::store::load_preferences().git_commit_card_height;
    let height = if from_preferences > 0. { from_preferences } else { DEFAULT_CARD_HEIGHT };
    CARD_HEIGHT.store(height.to_bits(), Ordering::Relaxed);
    px(height)
}

/// Measures the history view so a drag can turn the mouse y into a card height.
pub(crate) fn history_probe() -> impl IntoElement {
    canvas(
        |bounds, _, _| {
            VIEW_TOP.store(f32::from(bounds.origin.y).to_bits(), Ordering::Relaxed);
            VIEW_HEIGHT.store(f32::from(bounds.size.height).to_bits(), Ordering::Relaxed);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

fn save_card_height() {
    let mut preferences = agent::store::load_preferences();
    preferences.git_commit_card_height = f32::from_bits(CARD_HEIGHT.load(Ordering::Relaxed));
    agent::store::save_preferences(&preferences);
}

impl GitPanel {
    pub(crate) fn drag_card_height(&mut self, mouse_y: Pixels, cx: &mut Context<Self>) {
        if !DRAGGING.load(Ordering::Relaxed) {
            return;
        }
        let top = f32::from_bits(VIEW_TOP.load(Ordering::Relaxed));
        let view_height = f32::from_bits(VIEW_HEIGHT.load(Ordering::Relaxed));
        let max_height = (view_height * MAX_CARD_SHARE).max(MIN_CARD_HEIGHT);
        let height = (top + view_height - f32::from(mouse_y)).clamp(MIN_CARD_HEIGHT, max_height);
        CARD_HEIGHT.store(height.to_bits(), Ordering::Relaxed);
        cx.notify();
    }

    pub(crate) fn stop_card_drag(&mut self) {
        if DRAGGING.swap(false, Ordering::Relaxed) {
            save_card_height();
        }
    }

    /// The 5px strip on the card's top edge that starts a drag.
    pub(crate) fn render_card_handle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let hover = theme.primary.opacity(0.25);
        div()
            .id("git-commit-card-handle")
            .h(px(5.))
            .w_full()
            .flex_none()
            .cursor_row_resize()
            .flex()
            .flex_col()
            .justify_center()
            .child(div().h(px(1.)).w_full().bg(theme.sidebar_border))
            .hover(move |style| style.bg(hover))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                DRAGGING.store(true, Ordering::Relaxed);
                cx.stop_propagation();
            }))
    }
}
