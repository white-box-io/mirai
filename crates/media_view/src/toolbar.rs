//! Shared top toolbar for media tabs: file metadata and "Open in default app".

use std::path::Path;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::*;

use crate::open_external::open_in_default_program;

pub fn format_file_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

pub fn render_toolbar(path: &Path, subtitle: Option<String>, controls: Vec<AnyElement>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "File".to_string());
    let external_path = path.to_path_buf();
    h_flex()
        .w_full()
        .flex_none()
        .h(px(36.))
        .px_3()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(div().text_xs().font_semibold().text_color(theme.foreground).truncate().child(name))
        .children(subtitle.map(|text| div().text_xs().text_color(theme.muted_foreground).truncate().child(text)))
        .child(div().flex_1())
        .children(controls)
        .child(
            Button::new("media-open-external")
                .ghost()
                .small()
                .icon(ui::mirai_icon("external-link").size(ui::kit::tokens::ICON_14))
                .tooltip("Open in default app")
                .on_click(move |_, _, _| open_in_default_program(&external_path)),
        )
        .into_any_element()
}
