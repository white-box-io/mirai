//! The message box look: frame, control row, send and queue buttons, "+" button, model/effort/mode chips.
//! Sharp like Zed: the box takes a token radius, every button has 0 radius. Sizes come from `tokens`.

mod buttons;
mod chips;
mod frame;

pub use buttons::{add_button, queue_button, send_button};
pub use chips::{effort_bars, effort_chip_content, mode_chip_content, model_chip_content, pill, provider_mark};
pub use frame::{BOX_PADDING, composer_frame, control_row, is_compact};

use super::tokens;
use gpui_kit::*;

pub const CONTROL: Pixels = tokens::CHIP_HEIGHT;
pub const GLYPH: Pixels = tokens::ICON;
pub const GAP: Pixels = tokens::CHIP_GAP;
const ACTION: Pixels = tokens::CHIP_HEIGHT;
