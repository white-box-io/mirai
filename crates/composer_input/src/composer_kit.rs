//! The message box look lives in `ui::kit::composer`. This file re-exports it and adds the text area,
//! which needs the paste handler of this crate.

use gpui_kit::component::Size;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{Sizable as _, input::Textarea, input::TextareaState};
use gpui_kit::*;

pub use ui::kit::composer::*;

/// The text area. Its own inner padding at Small size is 8, so 8 box + 8 = the 16px edge; no extra side padding.
pub fn text_area(state: &Entity<TextareaState>) -> Textarea {
    Textarea::new(state).appearance(false).bordered(false).with_size(Size::Small).px(px(0.)).min_h(px(60.)).text_size(px(15.)).on_paste(crate::composer_paste::paste_handler(state.clone()))
}

/// The effort pill: bars, capitalised level name, chevron.
pub fn effort_chip_content(levels: &[String], effort: Option<&String>, theme: &Theme) -> Div {
    let label = effort.map(|level| crate::chat_pickers::capitalized(level)).unwrap_or_else(|| "Effort".to_string());
    ui::kit::composer::effort_chip_content(levels, effort, label, theme)
}
