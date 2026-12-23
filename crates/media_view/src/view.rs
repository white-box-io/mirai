//! Main GPUI entity (`MediaView`) rendered inside an editor tab for non-text files.

use std::path::{Path, PathBuf};

use gpui_kit::*;

use crate::audio::AudioState;
use crate::audio::player::AudioSummary;
use crate::detect::MediaKind;
use crate::hex::{HexPage, HexState};
use crate::image_preview::ImageState;
use crate::image_preview::decode::LoadedImage;
use crate::pdf::PdfState;
use crate::video::VideoState;

#[derive(Clone, Debug)]
pub enum MediaEvent {
    OpenAsText(PathBuf),
}

enum Mode {
    Image(ImageState),
    Audio(AudioState),
    Hex(HexState),
    Pdf(PdfState),
    Video(VideoState),
}

pub struct MediaView {
    path: PathBuf,
    kind: MediaKind,
    mode: Mode,
}

impl EventEmitter<MediaEvent> for MediaView {}

impl MediaView {
    pub fn new(path: PathBuf, kind: MediaKind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mode = match kind {
            MediaKind::Image => Mode::Image(ImageState::new(path.clone(), false, window, cx)),
            MediaKind::Svg => Mode::Image(ImageState::new(path.clone(), true, window, cx)),
            MediaKind::Audio => Mode::Audio(AudioState::new(path.clone(), window, cx)),
            MediaKind::Hex => Mode::Hex(HexState::new(path.clone(), window, cx)),
            MediaKind::Pdf => Mode::Pdf(PdfState::new(path.clone(), window, cx)),
            MediaKind::Video => Mode::Video(VideoState::new(path.clone(), window, cx)),
        };
        Self { path, kind, mode }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn kind(&self) -> MediaKind {
        self.kind
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.mode {
            Mode::Image(img) => img.reload(window, cx),
            Mode::Hex(hex) => hex.reload(window, cx),
            Mode::Pdf(pdf) => pdf.reload(),
            Mode::Video(video) => video.reload(),
            _ => {}
        }
        cx.notify();
    }

    pub fn close(&mut self, _cx: &mut Context<Self>) {
        match &mut self.mode {
            Mode::Audio(audio) => audio.stop(),
            Mode::Pdf(pdf) => pdf.hide(),
            Mode::Video(video) => video.hide(),
            _ => {}
        }
    }

    pub fn set_inactive(&mut self) {
        match &mut self.mode {
            Mode::Pdf(pdf) => pdf.hide(),
            Mode::Video(video) => video.hide(),
            _ => {}
        }
    }

    pub(crate) fn set_image_loaded(&mut self, result: Result<LoadedImage, String>) {
        if let Mode::Image(img) = &mut self.mode {
            img.set_loaded(result);
        }
    }

    pub(crate) fn set_audio_summary(&mut self, result: Result<AudioSummary, String>) {
        if let Mode::Audio(audio) = &mut self.mode {
            audio.set_summary(result);
        }
    }

    pub(crate) fn set_hex_page(&mut self, result: Result<HexPage, String>) {
        if let Mode::Hex(hex) = &mut self.mode {
            hex.set_page(result);
        }
    }

    pub(crate) fn as_image_mut(&mut self) -> Option<&mut ImageState> {
        match &mut self.mode {
            Mode::Image(img) => Some(img),
            _ => None,
        }
    }

    pub(crate) fn as_audio_mut(&mut self) -> Option<&mut AudioState> {
        match &mut self.mode {
            Mode::Audio(audio) => Some(audio),
            _ => None,
        }
    }

    pub(crate) fn as_hex_mut(&mut self) -> Option<&mut HexState> {
        match &mut self.mode {
            Mode::Hex(hex) => Some(hex),
            _ => None,
        }
    }
}

impl Render for MediaView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.mode {
            Mode::Image(img) => img.render(window, cx),
            Mode::Audio(audio) => audio.render(cx),
            Mode::Hex(hex) => hex.render(cx),
            Mode::Pdf(pdf) => pdf.render(cx),
            Mode::Video(video) => video.render(cx),
        }
    }
}
