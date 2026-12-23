//! File-type detection by extension for media preview tabs.

use std::path::Path;

/// Kind of non-text preview tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Image,
    Svg,
    Pdf,
    Audio,
    Video,
    Hex,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Svg => "SVG",
            Self::Pdf => "PDF",
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Hex => "Binary",
        }
    }
}

/// Detects a known media type from `path`'s extension; returns `None` for text or unknown binaries.
pub fn detect(path: &Path) -> Option<MediaKind> {
    if is_svg(path) {
        Some(MediaKind::Svg)
    } else if is_image(path) {
        Some(MediaKind::Image)
    } else if is_pdf(path) {
        Some(MediaKind::Pdf)
    } else if is_audio(path) {
        Some(MediaKind::Audio)
    } else if is_video(path) {
        Some(MediaKind::Video)
    } else {
        None
    }
}

pub fn is_image(path: &Path) -> bool {
    ext_matches(path, &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "avif", "tiff", "tif", "tga", "qoi"])
}

pub fn is_svg(path: &Path) -> bool {
    ext_matches(path, &["svg"])
}

pub fn is_pdf(path: &Path) -> bool {
    ext_matches(path, &["pdf"])
}

pub fn is_audio(path: &Path) -> bool {
    ext_matches(path, &["mp3", "wav", "ogg", "flac", "m4a", "aac", "wma", "opus"])
}

pub fn is_video(path: &Path) -> bool {
    ext_matches(path, &["mp4", "webm", "mov", "mkv", "m4v", "avi"])
}

fn ext_matches(path: &Path, allowed: &[&str]) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else { return false };
    allowed.iter().any(|candidate| ext.eq_ignore_ascii_case(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn detects_known_media_extensions_case_insensitively() {
        assert_eq!(detect(Path::new("pic.PNG")), Some(MediaKind::Image));
        assert_eq!(detect(Path::new("photo.avif")), Some(MediaKind::Image));
        assert_eq!(detect(Path::new("icon.svg")), Some(MediaKind::Svg));
        assert_eq!(detect(Path::new("doc.PDF")), Some(MediaKind::Pdf));
        assert_eq!(detect(Path::new("song.flac")), Some(MediaKind::Audio));
        assert_eq!(detect(Path::new("clip.mp4")), Some(MediaKind::Video));
        assert_eq!(detect(Path::new("main.rs")), None);
        assert_eq!(detect(Path::new("app.bin")), None);
    }
}
