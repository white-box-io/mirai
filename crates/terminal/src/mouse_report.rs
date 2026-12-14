use super::*;

pub(super) const BUTTON_LEFT: u8 = 0;
pub(super) const BUTTON_RIGHT: u8 = 2;
pub(super) const DRAG_FLAG: u8 = 32;
pub(super) const MOTION_NO_BUTTON: u8 = 35;
const SHIFT_BIT: u8 = 4;
const ALT_BIT: u8 = 8;
const CONTROL_BIT: u8 = 16;
/// The old X10 format cannot name cells past this column or line (zero-based).
const LEGACY_MAX_CELL: usize = 222;

pub(super) fn modifier_bits(modifiers: &Modifiers) -> u8 {
    let mut bits = 0;
    if modifiers.shift {
        bits |= SHIFT_BIT;
    }
    if modifiers.alt {
        bits |= ALT_BIT;
    }
    if modifiers.control {
        bits |= CONTROL_BIT;
    }
    bits
}

/// One mouse report: SGR (mode 1006) when `sgr`, else the old X10 bytes. None when the cell cannot be named.
pub(super) fn encode_mouse(code: u8, column: usize, line: usize, pressed: bool, sgr: bool) -> Option<Vec<u8>> {
    if sgr {
        let suffix = if pressed { 'M' } else { 'm' };
        return Some(format!("\x1b[<{code};{};{}{suffix}", column + 1, line + 1).into_bytes());
    }
    if column > LEGACY_MAX_CELL || line > LEGACY_MAX_CELL {
        return None;
    }
    let legacy_code = if pressed { code } else { (code & !3) | 3 };
    Some(vec![0x1b, b'[', b'M', 32 + legacy_code, 32 + column as u8 + 1, 32 + line as u8 + 1])
}

impl TerminalView {
    /// True when the program wants mouse events and Shift is not held (Shift keeps text selection).
    pub(super) fn mouse_reporting(&self, shift_held: bool) -> bool {
        !shift_held && self.term.lock().mode().intersects(TermMode::MOUSE_MODE)
    }

    pub(super) fn mouse_bytes(&self, code: u8, column: usize, line: usize, pressed: bool) -> Option<Vec<u8>> {
        let sgr = self.term.lock().mode().contains(TermMode::SGR_MOUSE);
        encode_mouse(code, column, line, pressed, sgr)
    }

    pub(super) fn report_mouse(&self, code: u8, position: Point<Pixels>, modifiers: &Modifiers, pressed: bool) {
        let (column, line) = self.screen_cell(position);
        if let Some(bytes) = self.mouse_bytes(code | modifier_bits(modifiers), column, line, pressed) {
            write_bytes(&self.notifier, bytes);
        }
    }

    pub(super) fn on_right_click_up(&mut self, event: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if self.mouse_reporting(event.modifiers.shift) {
            self.report_mouse(BUTTON_RIGHT, event.position, &event.modifiers, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn sgr_press_and_release() {
        assert_eq!(encode_mouse(0, 4, 9, true, true).unwrap(), b"\x1b[<0;5;10M".to_vec());
        assert_eq!(encode_mouse(0, 4, 9, false, true).unwrap(), b"\x1b[<0;5;10m".to_vec());
    }

    #[::core::prelude::v1::test]
    fn legacy_release_uses_button_three() {
        assert_eq!(encode_mouse(0, 0, 0, true, false).unwrap(), vec![0x1b, b'[', b'M', 32, 33, 33]);
        assert_eq!(encode_mouse(0, 0, 0, false, false).unwrap(), vec![0x1b, b'[', b'M', 35, 33, 33]);
    }

    #[::core::prelude::v1::test]
    fn legacy_drops_far_cells() {
        assert!(encode_mouse(0, 300, 0, true, false).is_none());
        assert!(encode_mouse(0, 300, 0, true, true).is_some());
    }

    #[::core::prelude::v1::test]
    fn modifiers_add_bits() {
        let modifiers = Modifiers { control: true, shift: true, ..Modifiers::default() };
        assert_eq!(modifier_bits(&modifiers), 20);
    }
}
