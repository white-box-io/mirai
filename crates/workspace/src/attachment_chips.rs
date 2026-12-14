//! Chips above the composer text for every `@"path"` file reference (pasted, dropped or picked).

use std::path::Path;

use gpui_kit::component::theme::Theme;
use gpui_kit::component::h_flex;
use gpui_kit::*;
use ui::kit::tokens;

const THUMBNAIL: f32 = 20.;
const NAME_MAX_WIDTH: f32 = 160.;
const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

/// The quoted paths in `@"path"` references, in order.
pub(crate) fn attached_paths(text: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("@\"") {
        let after = &rest[start + 2..];
        let Some(end) = after.find('"') else { break };
        paths.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    paths
}

/// The text without the reference to `path`.
pub(crate) fn without_reference(text: &str, path: &str) -> String {
    let reference = format!("@\"{path}\"");
    let removed = match text.find(&format!("{reference} ")) {
        Some(_) => text.replacen(&format!("{reference} "), "", 1),
        None => text.replacen(&reference, "", 1),
    };
    removed
}

fn is_image(path: &str) -> bool {
    Path::new(path).extension().and_then(|extension| extension.to_str()).is_some_and(|extension| IMAGE_EXTENSIONS.contains(&extension.to_lowercase().as_str()))
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

/// One chip: thumbnail or file icon, truncated name, remove button.
pub(crate) fn chip(index: usize, path: &str, theme: &Theme, on_remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement {
    let leading = if is_image(path) {
        img(Path::new(path).to_path_buf()).size(px(THUMBNAIL)).flex_none().into_any_element()
    } else {
        ui::mirai_icon("file").size(tokens::ICON_12).text_color(theme.muted_foreground).into_any_element()
    };
    h_flex()
        .id(SharedString::from(format!("attachment-chip-{index}")))
        .items_center()
        .gap_1()
        .h(px(24.))
        .px_1()
        .max_w_full()
        .rounded(tokens::BUTTON_RADIUS)
        .border_1()
        .border_color(ui::synara::hairline(theme))
        .child(leading)
        .child(div().max_w(px(NAME_MAX_WIDTH)).min_w_0().truncate().text_xs().text_color(theme.foreground).child(file_name(path)))
        .child(
            div()
                .id(SharedString::from(format!("attachment-remove-{index}")))
                .flex_none()
                .rounded(tokens::BUTTON_RADIUS)
                .cursor_pointer()
                .hover({
                    let fill = theme.list_hover;
                    move |style| style.bg(fill)
                })
                .child(ui::mirai_icon("close").size(tokens::ICON_12).text_color(theme.muted_foreground))
                .on_click(on_remove),
        )
}

/// A wrapping row of chips; None when nothing is attached.
pub(crate) fn chip_row(chips: Vec<AnyElement>) -> Option<AnyElement> {
    (!chips.is_empty()).then(|| h_flex().w_full().flex_wrap().gap_1().children(chips).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn finds_and_removes_references() {
        let text = "look @\"C:/a b/one.png\" and @\"two.txt\" ok";
        assert_eq!(attached_paths(text), vec!["C:/a b/one.png", "two.txt"]);
        assert_eq!(without_reference(text, "two.txt"), "look @\"C:/a b/one.png\" and ok");
    }
}
