//! The message box look: blue frame, control row, send and attach buttons, model, access, folder and branch chips.

mod buttons;
mod chips;
mod frame;

pub use buttons::{accent_button, add_button, send_button};
pub use chips::{context_chip, context_note, effort_bars, effort_chip_content, mode_chip_content, model_chip_content, pill, provider_mark};
pub use frame::{BOX_PADDING, ControlRowWidth, composer_frame, context_row, control_row};

use super::tokens;
use gpui_kit::*;

pub const CONTROL: Pixels = tokens::CHIP_HEIGHT;
pub const GLYPH: Pixels = tokens::ICON;
pub const GAP: Pixels = tokens::CHIP_GAP;
/// The round send button.
pub const SEND_SIZE: Pixels = px(32.);
