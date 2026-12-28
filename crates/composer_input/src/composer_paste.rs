//! Screenshots and files into a chat box: Ctrl+V of an image saves it under ~/.mirai/pastes and types
//! `@"path"`; files dropped on the box type one `@"path"` each. Agents get `@` files as attachments.

use std::path::{Path, PathBuf};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::TextareaState;
use gpui_kit::*;

/// Wraps a chat box so it takes pasted images and dropped files.
pub fn wrap(textarea: impl IntoElement, composer: &Entity<TextareaState>, id: &'static str) -> Stateful<Div> {
    let (paste_target, drop_target) = (composer.clone(), composer.clone());
    div()
        .id(id)
        .w_full()
        .rounded(ui::kit::tokens::radius_md())
        .capture_key_down(move |event: &KeyDownEvent, window, cx| {
            if !is_paste(event) {
                return;
            }
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = references_in_clipboard(&item)
            {
                paste_target.update(cx, |input, cx| input.insert(text, window, cx));
                cx.stop_propagation();
            }
        })
        .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().ring.opacity(0.08)))
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            let text = references_for(paths.paths());
            if text.is_empty() {
                return;
            }
            drop_target.update(cx, |input, cx| {
                input.insert(text, window, cx);
                input.focus(window, cx);
            });
        })
        .child(textarea)
}

fn is_paste(event: &KeyDownEvent) -> bool {
    let modifiers = &event.keystroke.modifiers;
    event.keystroke.key == "v" && modifiers.control && !modifiers.shift && !modifiers.alt
}

/// The Textarea paste hook: images and copied files become `@"path"` references. True when taken.
pub fn paste_handler(composer: Entity<TextareaState>) -> impl Fn(&ClipboardItem, &mut Window, &mut App) -> bool + 'static {
    move |item, window, cx| match references_in_clipboard(item) {
        Some(text) => {
            composer.update(cx, |input, cx| input.insert(text, window, cx));
            true
        }
        None => false,
    }
}

/// `@"path" ` references for a clipboard image (saved to a file) or copied files; None for plain text.
fn references_in_clipboard(item: &ClipboardItem) -> Option<String> {
    let image = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(image),
        _ => None,
    });
    if let Some(image) = image {
        let path = save_pasted_image(&image.bytes, image.format.extension(), &paths::mirai_dir().join("pastes"))?;
        return Some(format!("{} ", reference(&path)));
    }
    let files = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::ExternalPaths(files) => Some(references_for(files.paths())),
        _ => None,
    })?;
    (!files.is_empty()).then_some(files)
}

/// Files picked in the native dialog become references in the composer.
pub fn attach_paths(composer: &Entity<TextareaState>, picked: &[PathBuf], window: &mut Window, cx: &mut App) {
    let text = references_for(picked);
    if text.is_empty() {
        return;
    }
    composer.update(cx, |input, cx| {
        input.insert(text, window, cx);
        input.focus(window, cx);
    });
}

/// The files a paste holds: an image (saved to a file first) or copied files. Empty for plain text.
pub fn files_in_clipboard(item: &ClipboardItem) -> Vec<PathBuf> {
    let found = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(save_pasted_image(&image.bytes, image.format.extension(), &paths::mirai_dir().join("pastes")).into_iter().collect()),
        ClipboardEntry::ExternalPaths(files) => Some(files.paths().iter().filter(|path| path.is_file()).cloned().collect()),
        _ => None,
    });
    found.unwrap_or_default()
}

fn save_pasted_image(bytes: &[u8], extension: &str, folder: &Path) -> Option<PathBuf> {
    std::fs::create_dir_all(folder).ok()?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or(0);
    let path = folder.join(format!("paste-{stamp}.{extension}"));
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

pub fn reference(path: &Path) -> String {
    format!("@\"{}\"", path.display())
}

/// `@"a" @"b" ` for dropped files (folders are skipped: agents attach files only).
fn references_for(paths: &[PathBuf]) -> String {
    paths.iter().filter(|path| path.is_file()).map(|path| format!("{} ", reference(path))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn pasted_image_is_saved_and_referenced() {
        let folder = std::env::temp_dir().join(format!("mirai-paste-test-{}", std::process::id()));
        let path = save_pasted_image(&[137, 80, 78, 71], "png", &folder).expect("saved");
        assert_eq!(std::fs::read(&path).unwrap(), vec![137, 80, 78, 71]);
        assert!(reference(&path).starts_with("@\"") && reference(&path).ends_with(".png\""));
        let dropped = references_for(&[path.clone(), folder.clone()]);
        assert_eq!(dropped, format!("{} ", reference(&path)));
        let _ = std::fs::remove_dir_all(folder);
    }
}
