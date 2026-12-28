//! Mirai's motion: short entrance animations, timed by gpui and shaped by spanda's easing curves
//! (our own copy in vendor/spanda). An entrance plays once when its id first appears and again whenever
//! the id changes, so key it by what the content shows (a page, a commit), not by the frame.

use gpui_kit::*;
use std::time::Duration;

pub use spanda::Easing;

/// A page or a large area coming in.
pub const PAGE_ENTER: Duration = Duration::from_millis(200);
/// A side pane or card coming in.
pub const PANE_ENTER: Duration = Duration::from_millis(240);
/// A menu, popup list or hover card coming in.
pub const POP_ENTER: Duration = Duration::from_millis(140);
/// A new row in a running list (a reply's next step, a new answer).
pub const ROW_ENTER: Duration = Duration::from_millis(180);
/// How long the mouse rests on something before its hover card shows.
pub const HOVER_DELAY: Duration = Duration::from_millis(450);

/// A spanda curve as a gpui easing function, for `Animation::with_easing`.
pub fn easing(curve: Easing) -> impl Fn(f32) -> f32 + 'static {
    move |t| curve.apply(t)
}

/// Where an entrance starts from, relative to where the element rests.
#[derive(Clone, Copy)]
pub enum Start {
    /// A few pixels lower, rising into place.
    Below(f32),
    /// A few pixels to the right, sliding left into place.
    Right(f32),
}

/// `element` fading in from transparent while it moves `from` its offset into place.
pub fn enter<E: Styled + IntoElement + 'static>(
    element: E,
    id: impl Into<ElementId>,
    duration: Duration,
    curve: Easing,
    from: Start,
) -> AnyElement {
    element
        .with_animation(id, Animation::new(duration).with_easing(easing(curve)), move |element, progress| {
            let rest = 1. - progress;
            let element = element.relative().opacity(progress.clamp(0., 1.));
            match from {
                Start::Below(offset) => element.top(px(offset * rest)),
                Start::Right(offset) => element.left(px(offset * rest)),
            }
        })
        .into_any_element()
}

/// `element` fading in only, keeping its own position (safe for absolute scrims and overlays).
pub fn fade_in<E: Styled + IntoElement + 'static>(element: E, id: impl Into<ElementId>, duration: Duration) -> AnyElement {
    element
        .with_animation(id, Animation::new(duration).with_easing(easing(Easing::EaseOutCubic)), |element, progress| element.opacity(progress.clamp(0., 1.)))
        .into_any_element()
}

/// An absolute panel pinned with `right_0` coming in from the right edge.
pub fn slide_in_right<E: Styled + IntoElement + 'static>(element: E, id: impl Into<ElementId>, offset: f32) -> AnyElement {
    element
        .with_animation(id, Animation::new(PANE_ENTER).with_easing(easing(Easing::EaseOutQuint)), move |element, progress| {
            element.opacity(progress.clamp(0., 1.)).right(px(-offset * (1. - progress)))
        })
        .into_any_element()
}

/// The middle area's page coming in: a quick fade with a short rise, easing out (quint).
pub fn page_enter<E: Styled + IntoElement + 'static>(element: E, id: impl Into<ElementId>) -> AnyElement {
    enter(element, id, PAGE_ENTER, Easing::EaseOutQuint, Start::Below(6.))
}

/// A menu, popup list or hover card: a quick fade with a 4 px rise, easing out (cubic).
pub fn pop_enter<E: Styled + IntoElement + 'static>(element: E, id: impl Into<ElementId>) -> AnyElement {
    enter(element, id, POP_ENTER, Easing::EaseOutCubic, Start::Below(4.))
}

/// A new row at the end of a running list, rising into place.
pub fn row_enter<E: Styled + IntoElement + 'static>(element: E, id: impl Into<ElementId>) -> AnyElement {
    enter(element, id, ROW_ENTER, Easing::EaseOutCubic, Start::Below(4.))
}

/// A detail pane's content coming in from the right, easing out (cubic).
pub fn pane_enter<E: Styled + IntoElement + 'static>(element: E, id: impl Into<ElementId>) -> AnyElement {
    enter(element, id, PANE_ENTER, Easing::EaseOutCubic, Start::Right(14.))
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's own `test` attribute would shadow the standard one.
    use super::{Easing, easing};

    #[test]
    fn curves_start_at_zero_and_end_at_one() {
        for curve in [Easing::EaseOutQuint, Easing::EaseOutCubic] {
            let ease = easing(curve);
            assert!(ease(0.).abs() < 1e-6);
            assert!((ease(1.) - 1.).abs() < 1e-6);
            assert!(ease(0.5) > 0.5, "ease-out is past halfway at the midpoint");
        }
    }
}
