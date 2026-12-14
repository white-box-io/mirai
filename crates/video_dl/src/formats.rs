//! What the user picks (quality, container) turned into yt-dlp arguments.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Best,
    P1080,
    P720,
    P480,
    AudioMp3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Mp4,
    Mkv,
}

pub const QUALITIES: [Quality; 5] = [Quality::Best, Quality::P1080, Quality::P720, Quality::P480, Quality::AudioMp3];
pub const CONTAINERS: [Container; 2] = [Container::Mp4, Container::Mkv];

impl Quality {
    pub fn label(self) -> &'static str {
        match self {
            Quality::Best => "Best",
            Quality::P1080 => "1080p",
            Quality::P720 => "720p",
            Quality::P480 => "480p",
            Quality::AudioMp3 => "Audio only (MP3)",
        }
    }

    fn max_height(self) -> Option<u32> {
        match self {
            Quality::P1080 => Some(1080),
            Quality::P720 => Some(720),
            Quality::P480 => Some(480),
            Quality::Best | Quality::AudioMp3 => None,
        }
    }
}

impl Container {
    pub fn label(self) -> &'static str {
        match self {
            Container::Mp4 => "MP4",
            Container::Mkv => "MKV",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mkv => "mkv",
        }
    }
}

pub fn format_arguments(quality: Quality, container: Container) -> Vec<String> {
    if quality == Quality::AudioMp3 {
        return ["-f", "ba/b", "-x", "--audio-format", "mp3"].map(String::from).to_vec();
    }
    let selector = match quality.max_height() {
        Some(height) => format!("bv*[height<={height}]+ba/b[height<={height}]/bv*+ba/b"),
        None => "bv*+ba/b".to_string(),
    };
    vec!["-f".into(), selector, "--merge-output-format".into(), container.name().into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn audio_uses_mp3_extraction() {
        assert!(format_arguments(Quality::AudioMp3, Container::Mp4).contains(&"mp3".to_string()));
    }

    #[::core::prelude::v1::test]
    fn height_limit_is_in_selector() {
        let arguments = format_arguments(Quality::P720, Container::Mp4);
        assert!(arguments[1].contains("height<=720"));
        assert_eq!(arguments[3], "mp4");
    }
}
