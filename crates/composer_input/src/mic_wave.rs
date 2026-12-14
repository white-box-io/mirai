//! The live voice bars in the mic button: they follow the microphone while recording, then a soft wave
//! runs across them while the speech is turned into text.

use std::collections::VecDeque;
use std::sync::Mutex;

use gpui_kit::component::theme::Theme;
use gpui_kit::*;

pub const BAR_COUNT: usize = 5;
const BAR_WIDTH: f32 = 2.;
const BAR_GAP: f32 = 2.;
const LOWEST_BAR: f32 = 3.;
const TALLEST_BAR: f32 = 14.;
const WAVE_CYCLE_MS: u64 = 900;

static RECENT_LEVELS: Mutex<VecDeque<f32>> = Mutex::new(VecDeque::new());

/// Called every frame tick while recording; keeps the newest levels, one per bar.
pub fn push_level(level: f32) {
    let Ok(mut levels) = RECENT_LEVELS.lock() else { return };
    levels.push_back(boosted(level));
    while levels.len() > BAR_COUNT {
        levels.pop_front();
    }
}

pub fn clear_levels() {
    if let Ok(mut levels) = RECENT_LEVELS.lock() {
        levels.clear();
    }
}

/// Speech peaks sit low (0.05 to 0.3); a square root lifts them so the bars move visibly.
fn boosted(level: f32) -> f32 {
    (level * 2.5).clamp(0., 1.).sqrt()
}

fn recent_levels() -> Vec<f32> {
    let levels = RECENT_LEVELS.lock().map(|levels| levels.iter().copied().collect::<Vec<_>>()).unwrap_or_default();
    let mut padded = vec![0.; BAR_COUNT - levels.len().min(BAR_COUNT)];
    padded.extend(levels);
    padded
}

fn bar(height: f32, color: Hsla) -> Div {
    div().w(px(BAR_WIDTH)).h(px(height)).rounded(px(1.)).bg(color)
}

fn bar_row() -> Div {
    div().flex().h(px(TALLEST_BAR)).gap(px(BAR_GAP)).items_center()
}

/// Bars that follow the microphone, in the recording colour.
pub fn listening_bars(theme: &Theme) -> AnyElement {
    let color = theme.danger;
    bar_row()
        .children(recent_levels().into_iter().map(|level| bar(LOWEST_BAR + level * (TALLEST_BAR - LOWEST_BAR), color)))
        .into_any_element()
}

/// A wave travelling across the bars while the words are being worked out.
pub fn transcribing_bars(theme: &Theme) -> AnyElement {
    let color = theme.primary;
    let bars = (0..BAR_COUNT).map(move |index| {
        ui::animation_gate::animate_while_active(bar(LOWEST_BAR, color), ElementId::NamedInteger("mic-wave".into(), index as u64), WAVE_CYCLE_MS, move |bar, delta| {
            let phase = (delta - index as f32 / BAR_COUNT as f32) * std::f32::consts::TAU;
            let lift = (0.5 + 0.5 * phase.sin()).powi(2);
            bar.h(px(LOWEST_BAR + lift * (TALLEST_BAR * 0.7 - LOWEST_BAR))).opacity(0.45 + 0.55 * lift)
        })
    });
    bar_row().children(bars).into_any_element()
}
