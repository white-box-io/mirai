//! The message box look lives in `ui::kit::composer`. This file re-exports it and adds the text area,
//! which needs the paste handler of this crate.

use gpui_kit::component::Size;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{Sizable as _, input::Textarea, input::TextareaState};
use gpui_kit::*;

pub use ui::kit::composer::*;

/// The text area: 14 px text on 22 px lines, one line tall until you type more; the box around it has the padding.
pub fn text_area(state: &Entity<TextareaState>) -> Textarea {
    Textarea::new(state).appearance(false).bordered(false).with_size(Size::Small).p(px(0.)).min_h(px(22.)).text_size(px(14.)).line_height(px(22.)).on_paste(crate::composer_paste::paste_handler(state.clone()))
}

/// The effort pill: bars, capitalised level name, chevron.
pub fn effort_chip_content(levels: &[String], effort: Option<&String>, compact: bool, theme: &Theme) -> Div {
    let label = effort.map(|level| crate::chat_pickers::capitalized(level)).unwrap_or_else(|| "Effort".to_string());
    ui::kit::composer::effort_chip_content(levels, effort, label, compact, theme)
}
