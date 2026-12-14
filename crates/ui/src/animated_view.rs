//! Looping animations live in their own tiny view. An animation asks for a new frame every tick, and that
//! request marks the view being painted as changed: inside the big window view it would redraw the whole
//! window every frame; inside its own view only this small piece is rebuilt.

use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type MakeElement = Rc<dyn Fn() -> AnyElement>;

struct AnimatedView {
    make: MakeElement,
}

impl Render for AnimatedView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        (self.make)()
    }
}

thread_local! {
    /// One view per animation key (a thread id, a row id), so the animation keeps its phase when the parent redraws.
    static VIEWS: RefCell<HashMap<SharedString, Entity<AnimatedView>>> = RefCell::new(HashMap::new());
}

/// `make()` drawn inside the view kept for `key`. `make` runs on every redraw of that view, not only of the parent.
pub fn in_own_view(cx: &mut App, key: SharedString, make: impl Fn() -> AnyElement + 'static) -> AnyElement {
    let make: MakeElement = Rc::new(make);
    let existing = VIEWS.with(|views| views.borrow().get(&key).cloned());
    let view = match existing {
        Some(view) => {
            view.update(cx, |view, _| view.make = make);
            view
        }
        None => {
            let view = cx.new(|_| AnimatedView { make });
            VIEWS.with(|views| views.borrow_mut().insert(key, view.clone()));
            view
        }
    };
    view.into_any_element()
}
