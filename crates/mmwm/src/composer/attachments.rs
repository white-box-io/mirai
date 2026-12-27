//! Pictures and files that go with the next message: pasted, dropped or picked. They show above the text, and
//! become `@"path"` references when the message is sent, which every agent gets as attachments.

use std::path::{Path, PathBuf};

use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::shown::file_name;
use crate::kit::{Sound, play};
use crate::look;
use crate::window::regions::Region;

const THUMB_WIDTH: Pixels = px(72.);
const THUMB_HEIGHT: Pixels = px(52.);
const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

pub(crate) fn is_image(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| IMAGE_EXTENSIONS.contains(&extension.to_lowercase().as_str()))
}

/// The message as the agent gets it: the text, then a reference to each file.
pub(super) fn with_references(text: &str, files: &[PathBuf]) -> String {
    let references: Vec<String> = files.iter().map(|path| composer_input::composer_paste::reference(path)).collect();
    [text.trim().to_string(), references.join(" ")].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// A sent message taken apart again: its words, and the pictures it referred to. Other files stay in the text.
pub(crate) fn split_references(text: &str) -> (String, Vec<PathBuf>) {
    let (mut words, mut pictures) = (String::new(), Vec::new());
    let mut rest = text;
    while let Some(start) = rest.find("@\"") {
        let Some(length) = rest[start + 2..].find('"') else { break };
        let end = start + 2 + length;
        let path = PathBuf::from(&rest[start + 2..end]);
        if is_image(&path) {
            words.push_str(&rest[..start]);
            pictures.push(path);
        } else {
            words.push_str(&rest[..=end]);
        }
        rest = &rest[end + 1..];
    }
    words.push_str(rest);
    (words.trim().to_string(), pictures)
}

pub(crate) fn thumb(path: &Path, cx: &App) -> Div {
    let frame = div().h(THUMB_HEIGHT).flex_none().rounded(ui::kit::tokens::radius_md()).overflow_hidden().border_1().border_color(look::hairline(cx));
    if is_image(path) {
        return frame.w(THUMB_WIDTH).child(img(path.to_path_buf()).size_full().object_fit(ObjectFit::Cover));
    }
    let name = file_name(&path.to_string_lossy());
    let label = h_flex().h_full().px(px(10.)).gap(px(6.)).items_center().child(ui::mirai_icon("file").text_color(look::muted(cx)));
    frame.child(label.child(look::code(name, look::ink(cx), cx).max_w(px(160.)).truncate()))
}

impl MmwmWindow {
    pub(super) fn attach(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        for file in files.into_iter().filter(|file| file.is_file()) {
            if !self.attached.contains(&file) {
                self.attached.push(file);
            }
        }
        play(Sound::Mention);
        self.redraw(Region::Frame, cx);
    }

    pub(super) fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Attach".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = picked.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.attach(files, cx);
                this.focus_composer(window, cx);
            });
        })
        .detach();
    }

    pub(super) fn render_attachments(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.attached.is_empty() {
            return None;
        }
        let thumbs: Vec<AnyElement> = self.attached.iter().enumerate().map(|(index, path)| self.render_attachment(index, path, cx)).collect();
        Some(h_flex().px(px(6.)).flex_wrap().gap(px(8.)).children(thumbs).into_any_element())
    }

    fn render_attachment(&self, index: usize, path: &Path, cx: &mut Context<Self>) -> AnyElement {
        let remove = div()
            .id(("mmwm-attachment-remove", index))
            .absolute()
            .top(px(4.))
            .right(px(4.))
            .size(px(18.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(look::ink(cx))
            .invisible()
            .group_hover("mmwm-attachment", |style| style.visible())
            .child(ui::mirai_icon("close").size(px(14.)).text_color(look::card_bg(cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if index < this.attached.len() {
                    this.attached.remove(index);
                    play(Sound::Removed);
                    this.redraw(Region::Frame, cx);
                }
            }));
        let framed = div().relative().group("mmwm-attachment").child(thumb(path, cx)).child(remove);
        ui::motion::pop_enter(framed, SharedString::from(format!("mmwm-attachment-{}", path.display())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn pictures_leave_the_words_and_come_back() {
        let sent = with_references("look here ", &[PathBuf::from("C:/a b/one.PNG"), PathBuf::from("notes.md")]);
        assert_eq!(sent, "look here\n\n@\"C:/a b/one.PNG\" @\"notes.md\"");
        let (words, pictures) = split_references(&sent);
        assert_eq!(pictures, [PathBuf::from("C:/a b/one.PNG")]);
        assert!(words.starts_with("look here") && words.ends_with("@\"notes.md\""));
        assert_eq!(split_references("a @\"open").0, "a @\"open");
        assert_eq!(with_references("", &[PathBuf::from("x.png")]), "@\"x.png\"");
    }
}
