//! The Explorer's file tree width: 300px by default, 280px at least, drag the divider to change it, ⋯ → Reset panel width.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::MiraiWindow;

pub(crate) const DEFAULT_TREE_WIDTH: f32 = 300.;
const MIN_TREE_WIDTH: f32 = 280.;
const MAX_TREE_SHARE: f32 = 0.7;

static TREE_WIDTH: AtomicU32 = AtomicU32::new(0);
static ROW_LEFT: AtomicU32 = AtomicU32::new(0);
static ROW_WIDTH: AtomicU32 = AtomicU32::new(0);
static DRAGGING: AtomicBool = AtomicBool::new(false);

pub(crate) fn tree_width() -> Pixels {
    let saved = f32::from_bits(TREE_WIDTH.load(Ordering::Relaxed));
    if saved > 0. {
        return px(saved);
    }
    let from_preferences = agent::store::load_preferences().explorer_tree_width;
    let width = if from_preferences > 0. { from_preferences.max(MIN_TREE_WIDTH) } else { DEFAULT_TREE_WIDTH };
    TREE_WIDTH.store(width.to_bits(), Ordering::Relaxed);
    px(width)
}

fn set_tree_width(width: f32) {
    TREE_WIDTH.store(width.to_bits(), Ordering::Relaxed);
}

fn save_tree_width() {
    let mut preferences = agent::store::load_preferences();
    preferences.explorer_tree_width = f32::from_bits(TREE_WIDTH.load(Ordering::Relaxed));
    agent::store::save_preferences(&preferences);
}

/// Measures the explorer row so a drag can turn the mouse x into a tree width.
pub(crate) fn row_probe() -> impl IntoElement {
    canvas(
        |bounds, _, _| {
            ROW_LEFT.store(f32::from(bounds.origin.x).to_bits(), Ordering::Relaxed);
            ROW_WIDTH.store(f32::from(bounds.size.width).to_bits(), Ordering::Relaxed);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

pub(crate) fn is_dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

impl MiraiWindow {
    pub(crate) fn drag_tree_width(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        if !is_dragging() {
            return;
        }
        let left = f32::from_bits(ROW_LEFT.load(Ordering::Relaxed));
        let row_width = f32::from_bits(ROW_WIDTH.load(Ordering::Relaxed));
        let max_width = (row_width * MAX_TREE_SHARE).max(MIN_TREE_WIDTH);
        set_tree_width((f32::from(mouse_x) - left).clamp(MIN_TREE_WIDTH, max_width));
        cx.notify();
    }

    pub(crate) fn stop_tree_drag(&mut self) {
        if DRAGGING.swap(false, Ordering::Relaxed) {
            save_tree_width();
        }
    }

    pub(crate) fn reset_tree_width(&mut self, cx: &mut Context<Self>) {
        set_tree_width(DEFAULT_TREE_WIDTH);
        save_tree_width();
        cx.notify();
    }

    /// The 6px strip on the tree's right edge that starts a drag.
    pub(crate) fn render_tree_divider(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = ui::synara::inset_border(cx);
        let hover = cx.theme().primary.opacity(0.5);
        div()
            .id("explorer-tree-divider")
            .w(px(5.))
            .h_full()
            .flex_none()
            .cursor_col_resize()
            .flex()
            .justify_center()
            .child(div().w(px(1.)).h_full().bg(line))
            .hover(move |style| style.bg(hover.opacity(0.25)))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                DRAGGING.store(true, Ordering::Relaxed);
                cx.stop_propagation();
            }))
    }
}
