//! Keyboard on the paper: arrows nudge, Delete removes, Ctrl+D duplicates, Ctrl+Z and Ctrl+Y undo and redo.

use gpui_kit::*;

use crate::qr_page::QrStudioView;

impl QrStudioView {
    fn typing(&self, window: &Window, cx: &App) -> bool {
        self.fields.values().any(|input| input.read(cx).focus_handle(cx).is_focused(window)) || self.batch_area.read(cx).focus_handle(cx).is_focused(window)
    }

    pub(in crate::qr_page) fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing(window, cx) {
            if event.keystroke.key == "escape" {
                window.focus(&self.focus, cx);
                cx.stop_propagation();
            }
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let step = if modifiers.shift { 5.0 } else { 1.0 };
        let handled = match (event.keystroke.key.as_str(), modifiers.control) {
            ("z", true) if modifiers.shift => {
                self.redo(window, cx);
                true
            }
            ("z", true) => {
                self.undo(window, cx);
                true
            }
            ("y", true) => {
                self.redo(window, cx);
                true
            }
            ("d", true) => {
                self.duplicate_selected(window, cx);
                true
            }
            ("delete" | "backspace", false) => {
                self.delete_selected(window, cx);
                true
            }
            ("left", false) => self.nudge(-step, 0.0, cx),
            ("right", false) => self.nudge(step, 0.0, cx),
            ("up", false) => self.nudge(0.0, -step, cx),
            ("down", false) => self.nudge(0.0, step, cx),
            ("escape", false) => {
                self.select(None, window, cx);
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
        }
    }

    fn nudge(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) -> bool {
        if self.selected.is_none() {
            return false;
        }
        self.nudge_selected(dx, dy, cx);
        true
    }
}
