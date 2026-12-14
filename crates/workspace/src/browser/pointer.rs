//! Mouse click and drag as DevTools `Input.dispatchMouseEvent` steps. Points are CSS pixels in the page viewport.

use serde_json::json;

use super::keys::Step;

pub(crate) type Point = (f64, f64);

const DEFAULT_DRAG_STEPS: u32 = 12;
const MAX_DRAG_STEPS: u32 = 200;

fn mouse(kind: &str, (x, y): Point, button: &str, buttons: u32, click_count: u32) -> Step {
    ("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": click_count, "pointerType": "mouse" }))
}

pub(crate) fn click_steps(point: Point) -> Vec<Step> {
    vec![mouse("mouseMoved", point, "none", 0, 0), mouse("mousePressed", point, "left", 1, 1), mouse("mouseReleased", point, "left", 0, 1)]
}

pub(crate) fn drag_step_count(requested: u32) -> u32 {
    if requested == 0 { DEFAULT_DRAG_STEPS } else { requested.min(MAX_DRAG_STEPS) }
}

/// Press at `from`, `steps` moves in a straight line, release at `to`.
pub(crate) fn drag_steps(from: Point, to: Point, steps: u32) -> Vec<Step> {
    let count = drag_step_count(steps);
    let mut list = vec![mouse("mouseMoved", from, "none", 0, 0), mouse("mousePressed", from, "left", 1, 1)];
    for index in 1..=count {
        let fraction = f64::from(index) / f64::from(count);
        let point = (from.0 + (to.0 - from.0) * fraction, from.1 + (to.1 - from.1) * fraction);
        list.push(mouse("mouseMoved", point, "left", 1, 0));
    }
    list.push(mouse("mouseReleased", to, "left", 0, 1));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_is_move_press_release() {
        let steps = click_steps((10., 20.));
        let kinds: Vec<_> = steps.iter().map(|step| step.1["type"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["mouseMoved", "mousePressed", "mouseReleased"]);
    }

    #[test]
    fn drag_ends_on_the_target() {
        let steps = drag_steps((0., 0.), (100., 50.), 4);
        assert_eq!(steps.len(), 2 + 4 + 1);
        assert_eq!(steps[steps.len() - 1].1["x"], 100.0);
        assert_eq!(steps[steps.len() - 2].1["y"], 50.0);
    }
}
