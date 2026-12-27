//! Letter, colour and words for a changed file, like GitHub Desktop's status badges.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::git_cli::{ChangeKind, ChangedFile};

pub struct StatusStyle {
    pub letter: &'static str,
    pub color: Hsla,
    pub meaning: &'static str,
}

fn shown_kind(file: &ChangedFile) -> Option<ChangeKind> {
    let staged_new = file.staged.filter(|kind| matches!(kind, ChangeKind::Added | ChangeKind::Renamed));
    staged_new.or(file.unstaged).or(file.staged)
}

pub fn status_style(file: &ChangedFile, cx: &App) -> StatusStyle {
    let palette = theme::palette(cx);
    if file.conflicted {
        return StatusStyle { letter: "U", color: palette.red, meaning: "Merge conflict" };
    }
    if file.untracked {
        return StatusStyle { letter: "U", color: palette.green, meaning: "Untracked" };
    }
    match shown_kind(file) {
        Some(ChangeKind::Added) => StatusStyle { letter: "A", color: palette.green, meaning: "Added" },
        Some(ChangeKind::Deleted) => StatusStyle { letter: "D", color: palette.red, meaning: "Deleted" },
        Some(ChangeKind::Renamed) => StatusStyle { letter: "R", color: palette.amber, meaning: "Renamed" },
        Some(ChangeKind::TypeChanged) => StatusStyle { letter: "T", color: palette.amber, meaning: "Type changed" },
        _ => StatusStyle { letter: "M", color: palette.amber, meaning: "Modified" },
    }
}

/// The plain status letter in its colour.
pub fn status_badge(style: &StatusStyle) -> impl IntoElement + use<> {
    h_flex()
        .w(px(14.))
        .flex_none()
        .justify_center()
        .font_family(theme::CODE_FONT)
        .text_color(style.color)
        .text_xs()
        .child(style.letter)
}
