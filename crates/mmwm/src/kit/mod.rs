//! mmwm's own small pieces: buttons, segments, state notes and the moving marks. Every page builds from these.

pub mod buttons;
pub mod marks;
mod segment;
mod state_note;

pub use buttons::{ghost_button, icon_button, ink_button, outline_button};
pub use marks::{drive_mark, provider_logo, status_ring, unread_dot};
pub use segment::segment;
pub use state_note::state_note;

pub use agent::sounds::Sound;

/// A soft sound for something you did. Quiet when sounds are off in Settings.
pub fn play(sound: Sound) {
    agent::sounds::play(sound);
}

/// "1 file", "4 files".
pub fn plural(count: usize, word: &str) -> String {
    if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") }
}
