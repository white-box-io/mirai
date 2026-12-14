//! Simple PDF preview: shows file info and opens in default viewer.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, v_flex};
use gpui_kit::*;
use std::path::Path;

/// Check if a file is a PDF based on extension
pub fn is_pdf(path: &Path) -> bool {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        ext.eq_ignore_ascii_case("pdf")
    } else {
        false
    }
}

/// Render simple PDF preview UI
pub fn render_pdf(
    path: &Path,
    file_size: u64,
    cx: &App,
) -> impl IntoElement {
    let path_clone = path.to_path_buf();

    let filename = path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document.pdf")
        .to_string();

    let size_text = format_file_size(file_size);

    v_flex()
        .items_center()
        .justify_center()
        .size_full()
        .gap_6()
        .p_6()
        .bg(cx.theme().background)
        .child(
            // PDF icon (using text_size for large emoji)
            div()
                .text_base()
                .text_size(px(72.))
                .child("📄")
        )
        .child(
            // File name
            div()
                .text_lg()
                .font_semibold()
                .text_color(cx.theme().foreground)
                .child(filename)
        )
        .child(
            // File size
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(size_text)
        )
        .child(
            // Open button
            div()
                .px_6()
                .py_3()
                .bg(cx.theme().primary)
                .text_color(cx.theme().primary_foreground)
                .rounded_lg()
                .cursor_pointer()
                .font_medium()
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| crate::open_external::open_in_default_program(&path_clone))
                .child("Open PDF")
        )
}

fn format_file_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} bytes", bytes)
    }
}
