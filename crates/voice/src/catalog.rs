//! What the user can download: the two engines, Piper voices and whisper models. Each item is a few files
//! under `~/.mirai/voice/<kind>/<id>/`. A zip is unpacked with Windows' own `tar`.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Piper or whisper.cpp program.
    Engine,
    PiperVoice,
    WhisperModel,
}

pub struct Item {
    pub id: &'static str,
    pub kind: Kind,
    pub name: &'static str,
    pub size_bytes: u64,
    /// (url, file name inside the item's folder).
    pub files: &'static [(&'static str, &'static str)],
}

pub const ITEMS: &[Item] = &[
    Item { id: "piper-engine", kind: Kind::Engine, name: "Piper (reads aloud)", size_bytes: 22_477_236, files: &[("https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip", "piper.zip")] },
    Item { id: "whisper-engine", kind: Kind::Engine, name: "whisper.cpp (listens)", size_bytes: 3_832_432, files: &[("https://github.com/ggml-org/whisper.cpp/releases/download/v1.8.2/whisper-bin-x64.zip", "whisper.zip")] },
    Item { id: "voice-lessac", kind: Kind::PiperVoice, name: "Lessac, US English", size_bytes: 63_201_294, files: &[
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/medium/en_US-lessac-medium.onnx", "voice.onnx"),
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/medium/en_US-lessac-medium.onnx.json", "voice.onnx.json"),
    ] },
    Item { id: "voice-amy", kind: Kind::PiperVoice, name: "Amy, US English", size_bytes: 63_221_984, files: &[
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/amy/medium/en_US-amy-medium.onnx", "voice.onnx"),
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/amy/medium/en_US-amy-medium.onnx.json", "voice.onnx.json"),
    ] },
    Item { id: "voice-ryan", kind: Kind::PiperVoice, name: "Ryan, US English", size_bytes: 63_221_984, files: &[
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/ryan/medium/en_US-ryan-medium.onnx", "voice.onnx"),
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/ryan/medium/en_US-ryan-medium.onnx.json", "voice.onnx.json"),
    ] },
    Item { id: "voice-alan", kind: Kind::PiperVoice, name: "Alan, British English", size_bytes: 63_221_984, files: &[
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_GB/alan/medium/en_GB-alan-medium.onnx", "voice.onnx"),
        ("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_GB/alan/medium/en_GB-alan-medium.onnx.json", "voice.onnx.json"),
    ] },
    Item { id: "whisper-tiny", kind: Kind::WhisperModel, name: "Whisper tiny (English, fastest)", size_bytes: 77_704_715, files: &[("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin", "model.bin")] },
    Item { id: "whisper-base", kind: Kind::WhisperModel, name: "Whisper base (English)", size_bytes: 147_964_211, files: &[("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin", "model.bin")] },
    Item { id: "whisper-small", kind: Kind::WhisperModel, name: "Whisper small (English, best)", size_bytes: 487_614_201, files: &[("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin", "model.bin")] },
];

pub fn find(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.id == id)
}

pub fn items_of_kind(kind: Kind) -> impl Iterator<Item = &'static Item> {
    ITEMS.iter().filter(move |item| item.kind == kind)
}

impl Item {
    pub fn folder(&self) -> PathBuf {
        paths::mirai_dir().join("voice").join(self.id)
    }

    /// Where the item's real files are after the download finished.
    pub(crate) fn final_files(&self) -> Vec<PathBuf> {
        match self.kind {
            Kind::Engine => vec![self.folder().join("installed")],
            _ => self.files.iter().map(|(_, name)| self.folder().join(name)).collect(),
        }
    }
}

pub fn installed(item: &Item) -> bool {
    item.final_files().iter().all(|file| file.exists())
}

pub fn delete(item: &Item) {
    let _ = std::fs::remove_dir_all(item.folder());
}

/// First file called `name` below `folder` (zips unpack into a subfolder).
pub(crate) fn find_file(folder: &std::path::Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|file| file.eq_ignore_ascii_case(name)) {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_every_item_has_files() {
        for (index, item) in ITEMS.iter().enumerate() {
            assert!(!item.files.is_empty());
            assert!(ITEMS[index + 1..].iter().all(|other| other.id != item.id), "{}", item.id);
        }
    }

    #[test]
    fn finds_by_id() {
        assert_eq!(find("whisper-base").map(|item| item.kind), Some(Kind::WhisperModel));
        assert!(find("nope").is_none());
    }
}
