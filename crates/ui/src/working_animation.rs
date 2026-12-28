//! The "working" loaders: Drive (grid sweep) and Bloom (the Mirai mark lighting up).

use std::f32::consts::{PI, TAU};

use crate::animation_gate::animate_while_active;
use agent::store::WorkingAnimation;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

const DRIVE_CYCLE_MS: f32 = 650.;
const DRIVE_STEP_MS: f32 = 90.;

const BLOOM_CYCLE_MS: u64 = 1600;
/// Bigger than an icon on purpose: it is the one moving thing on screen while a thread works.
const BLOOM_SIZE: f32 = 22.;
/// Drive's cells and the gap between them.
const DRIVE_CELL: f32 = 6.;
const DRIVE_GAP: f32 = 2.;
const BLOOM_DIM_OPACITY: f32 = 0.25;
/// Share of the cycle one sparkle stays lit.
const BLOOM_LIT_SHARE: f32 = 0.3;
/// Large sparkles follow their small neighbour by half a beat (a beat is a quarter cycle).
const BLOOM_LARGE_DELAY: f32 = 0.125;
const CIRCLE_SEGMENTS: usize = 24;

const SMALL_CENTRES: [(f32, f32); 4] = [(50., 10.), (90., 50.), (50., 90.), (10., 50.)];
const LARGE_CENTRES: [(f32, f32); 4] = [(30., 30.), (70., 30.), (70., 70.), (30., 70.)];
const SMALL_RADIUS: f32 = 7.;
const LARGE_RADIUS: f32 = 17.;
const SMALL_BEND: f32 = 1.05;
const LARGE_BEND: f32 = 2.04;
const CENTRE_RADIUS: f32 = 11.;

/// 0 -> 1 -> 0 over one cycle, smooth at both ends.
pub fn wave(delta: f32) -> f32 {
    (1. - (delta * TAU).cos()) / 2.
}

/// Opacity of one sparkle at `delta` (0..1 through the loop) when it lights up at `offset` of the loop:
/// dim, a smooth rise to full, and back to dim.
pub fn sparkle_opacity(delta: f32, offset: f32) -> f32 {
    let since_start = (delta - offset).rem_euclid(1.) / BLOOM_LIT_SHARE;
    if since_start >= 1. {
        return BLOOM_DIM_OPACITY;
    }
    let lit = (since_start * PI).sin().powi(2);
    BLOOM_DIM_OPACITY + (1. - BLOOM_DIM_OPACITY) * lit
}

/// Scale of the centre circle: breathes between 0.85 and 1.
pub fn centre_scale(delta: f32) -> f32 {
    0.85 + 0.15 * wave(delta)
}

/// The loader for a running thread, in the chosen style.
pub fn working_loader(animation: WorkingAnimation, color: Hsla) -> AnyElement {
    match animation {
        WorkingAnimation::Drive => drive_loader(color).into_any_element(),
        WorkingAnimation::Bloom => bloom_loader(color).into_any_element(),
    }
}

/// A 3×3 grid of 6 px cells; a chevron of light sweeps right, a new front every 650 ms.
pub fn drive_loader(color: Hsla) -> impl IntoElement {
    let cell = |index: usize| {
        let (row, column) = (index / 3, index % 3);
        let delay = (column + row.abs_diff(1)) as f32 * DRIVE_STEP_MS / DRIVE_CYCLE_MS;
        animate_while_active(
            div().size(px(DRIVE_CELL)).rounded(px(1.5)).bg(color),
            SharedString::from(format!("drive-cell-{index}")),
            DRIVE_CYCLE_MS as u64,
            move |cell, delta| {
                let phase = (delta - delay).rem_euclid(1.);
                cell.opacity(0.15 + 0.85 * wave(phase).powi(2))
            },
        )
    };
    v_flex().gap(px(DRIVE_GAP)).children((0..3).map(move |row| h_flex().gap(px(DRIVE_GAP)).children((0..3).map(move |column| cell(row * 3 + column)))))
}

/// The Mirai mark drawn as paths: small sparkles light up clockwise, large ones follow, the centre breathes.
pub fn bloom_loader(color: Hsla) -> impl IntoElement {
    animate_while_active(
        div().size(px(BLOOM_SIZE)).flex_none(),
        "bloom-loader",
        BLOOM_CYCLE_MS,
        move |holder, delta| holder.child(bloom_canvas(delta, color)),
    )
}

fn bloom_canvas(delta: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let unit = bounds.size.width.as_f32() / 100.;
            let to_point = |x: f32, y: f32| point(bounds.origin.x + px(x * unit), bounds.origin.y + px(y * unit));
            for (index, (x, y)) in SMALL_CENTRES.into_iter().enumerate() {
                let offset = index as f32 / 4.;
                paint_sparkle(window, &to_point, (x, y), SMALL_RADIUS, SMALL_BEND, color.opacity(sparkle_opacity(delta, offset)));
            }
            for (index, (x, y)) in LARGE_CENTRES.into_iter().enumerate() {
                let offset = index as f32 / 4. + BLOOM_LARGE_DELAY;
                paint_sparkle(window, &to_point, (x, y), LARGE_RADIUS, LARGE_BEND, color.opacity(sparkle_opacity(delta, offset)));
            }
            paint_centre(window, &to_point, CENTRE_RADIUS * centre_scale(delta), color);
        },
    )
    .size_full()
}

/// A four-point star with curved sides: tips at the radius, sides bent towards the centre.
fn paint_sparkle(window: &mut Window, to_point: &dyn Fn(f32, f32) -> Point<Pixels>, centre: (f32, f32), radius: f32, bend: f32, color: Hsla) {
    let (x, y) = centre;
    let mut builder = PathBuilder::fill();
    builder.move_to(to_point(x, y - radius));
    builder.curve_to(to_point(x + radius, y), to_point(x + bend, y - bend));
    builder.curve_to(to_point(x, y + radius), to_point(x + bend, y + bend));
    builder.curve_to(to_point(x - radius, y), to_point(x - bend, y + bend));
    builder.curve_to(to_point(x, y - radius), to_point(x - bend, y - bend));
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_centre(window: &mut Window, to_point: &dyn Fn(f32, f32) -> Point<Pixels>, radius: f32, color: Hsla) {
    let points: Vec<Point<Pixels>> = (0..CIRCLE_SEGMENTS)
        .map(|step| {
            let angle = TAU * step as f32 / CIRCLE_SEGMENTS as f32;
            to_point(50. + radius * angle.cos(), 50. + radius * angle.sin())
        })
        .collect();
    let mut builder = PathBuilder::fill();
    builder.add_polygon(&points, true);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::{BLOOM_DIM_OPACITY, BLOOM_LARGE_DELAY, BLOOM_LIT_SHARE, centre_scale, sparkle_opacity};

    #[test]
    fn sparkle_is_dim_before_and_after_its_turn() {
        assert!((sparkle_opacity(0.5, 0.) - BLOOM_DIM_OPACITY).abs() < 1e-6);
        assert!((sparkle_opacity(0.9, 0.25) - BLOOM_DIM_OPACITY).abs() < 1e-6);
    }

    #[test]
    fn sparkle_peaks_at_the_middle_of_its_turn() {
        let peak = sparkle_opacity(BLOOM_LIT_SHARE / 2., 0.);
        assert!((peak - 1.).abs() < 1e-5);
    }

    #[test]
    fn sparkle_phase_wraps_around_the_loop() {
        let peak_delta = (0.75 + BLOOM_LIT_SHARE / 2.).rem_euclid(1.);
        assert!((sparkle_opacity(peak_delta, 0.75) - 1.).abs() < 1e-5);
    }

    #[test]
    fn large_sparkle_follows_the_small_one() {
        let delta = BLOOM_LIT_SHARE / 2.;
        assert!(sparkle_opacity(delta, 0.) > sparkle_opacity(delta, BLOOM_LARGE_DELAY));
    }

    #[test]
    fn opacity_stays_in_range() {
        for step in 0..=100 {
            let opacity = sparkle_opacity(step as f32 / 100., 0.375);
            assert!((BLOOM_DIM_OPACITY - 1e-6..=1. + 1e-6).contains(&opacity));
        }
    }

    #[test]
    fn centre_scale_breathes_between_085_and_1() {
        assert!((centre_scale(0.) - 0.85).abs() < 1e-6);
        assert!((centre_scale(0.5) - 1.).abs() < 1e-6);
    }
}
