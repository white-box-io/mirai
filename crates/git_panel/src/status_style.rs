//! Letter, colour and words for a changed file, like GitHub Desktop's status badges.

use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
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
    let theme = cx.theme();
    if file.conflicted {
        return StatusStyle { letter: "U", color: theme.magenta, meaning: "Merge conflict" };
    }
    if file.untracked {
        return StatusStyle { letter: "U", color: theme.magenta, meaning: "Untracked" };
    }
    match shown_kind(file) {
        Some(ChangeKind::Added) => StatusStyle { letter: "A", color: theme.success, meaning: "Added" },
        Some(ChangeKind::Deleted) => StatusStyle { letter: "D", color: theme.danger, meaning: "Deleted" },
        Some(ChangeKind::Renamed) => StatusStyle { letter: "R", color: theme.info, meaning: "Renamed" },
        Some(ChangeKind::TypeChanged) => StatusStyle { letter: "T", color: theme.warning, meaning: "Type changed" },
        _ => StatusStyle { letter: "M", color: theme.warning, meaning: "Modified" },
    }
}

/// Zed's look: an outlined square with a dot (modified), minus (deleted) or plus (new), in the status colour.
pub fn status_icon(style: &StatusStyle) -> impl IntoElement + use<> {
    let name = match style.letter {
        "D" => "square-minus",
        "A" | "U" => "square-plus",
        _ => "square-dot",
    };
    ui::mirai_icon(name).small().text_color(style.color)
}

pub fn status_badge(style: &StatusStyle) -> impl IntoElement + use<> {
    h_flex()
        .size_5()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(ui::kit::scale::radius_none())
        .bg(style.color.opacity(0.16))
        .text_color(style.color)
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .child(style.letter)
}
