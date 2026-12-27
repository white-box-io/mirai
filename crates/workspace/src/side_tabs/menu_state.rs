//! The sidebar's ⋯ menu: whether it is open, the tab it hangs from, and how it floats under it, takes focus,
//! and closes on Escape or a press outside.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::*;

use crate::MiraiWindow;

/// From the ⋯ tab's top to the menu's.
const MENU_TOP: Pixels = px(32.);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ActivityMenu {
    More,
}

type ButtonBounds = Rc<RefCell<Option<Bounds<Pixels>>>>;

pub(crate) struct ActivityMenus {
    open: Option<ActivityMenu>,
    focus: FocusHandle,
    /// Where the menu's button was last painted, so a press on it is not taken as a press outside the menu.
    more_button: ButtonBounds,
}

impl ActivityMenus {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self { open: None, focus: cx.focus_handle(), more_button: ButtonBounds::default() }
    }

    fn button_bounds(&self, menu: ActivityMenu) -> ButtonBounds {
        match menu {
            ActivityMenu::More => self.more_button.clone(),
        }
    }
}

impl MiraiWindow {
    pub(crate) fn activity_menu_open(&self, menu: ActivityMenu) -> bool {
        self.activity_menus.open == Some(menu)
    }

    /// The menu's button: opens the menu, or closes it when it is already open.
    pub(crate) fn toggle_activity_menu(&mut self, menu: ActivityMenu, window: &mut Window, cx: &mut Context<Self>) {
        if self.activity_menu_open(menu) {
            self.close_activity_menu(cx);
            return;
        }
        self.activity_menus.open = Some(menu);
        window.focus(&self.activity_menus.focus, cx);
        cx.notify();
    }

    pub(crate) fn close_activity_menu(&mut self, cx: &mut Context<Self>) {
        if self.activity_menus.open.take().is_some() {
            cx.notify();
        }
    }

    /// The button that opens `menu` and, when given (the menu is open), `body` floating under it, right edges aligned.
    pub(crate) fn activity_menu_anchor(&self, menu: ActivityMenu, button: impl IntoElement, body: Option<AnyElement>, cx: &mut Context<Self>) -> Div {
        let bounds = self.activity_menus.button_bounds(menu);
        let tracker = canvas(move |painted, _, _| *bounds.borrow_mut() = Some(painted), |_, _, _, _| {}).absolute().top_0().left_0().size_full();
        let floating = body.map(|body| self.float_activity_menu(menu, body, cx));
        div().relative().flex_none().child(button).child(tracker).children(floating)
    }

    fn float_activity_menu(&self, menu: ActivityMenu, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let bounds = self.activity_menus.button_bounds(menu);
        let panel = div()
            .id("activity-menu")
            .relative()
            .occlude()
            .track_focus(&self.activity_menus.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_activity_menu(cx);
                }
            }))
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                // A press on the menu's own button is left to the button, which closes the menu.
                let on_button = bounds.borrow().is_some_and(|button| button.contains(&event.position));
                if !on_button {
                    this.close_activity_menu(cx);
                }
            }))
            .child(body)
            // Native webviews (extension views, the browser) step aside so the menu shows above them.
            .child(crate::browser_overlay::overlay_probe());
        div().absolute().top(MENU_TOP).right_0().child(deferred(anchored().anchor(Anchor::TopRight).child(panel)).with_priority(1)).into_any_element()
    }
}
