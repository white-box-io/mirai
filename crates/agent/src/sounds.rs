//! UI sounds: Mirai's soft set in `assets/sounds/soft` (WAV, trimmed and levelled from the library in
//! `assets/sounds/ui`; rebuilt by `scripts/make_soft_sounds.py`), embedded in the exe.
//! One background thread owns the audio device; `play` only queues a message, so it never blocks.
//! The same sound twice within a moment plays once, so fast clicking or arrow keys never rattle.

use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const DEFAULT_VOLUME: u8 = 60;
/// A repeat of the same sound inside this gap is dropped.
const REPEAT_GAP: Duration = Duration::from_millis(90);

static ENABLED: AtomicBool = AtomicBool::new(false);
static VOLUME: AtomicU8 = AtomicU8::new(DEFAULT_VOLUME);
static LOADED: AtomicBool = AtomicBool::new(false);
static PLAYER: OnceLock<Mutex<Sender<(Sound, u8)>>> = OnceLock::new();
static LAST_PLAYED: Mutex<Option<(Sound, Instant)>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    /// A thread, tab or list row picked.
    ThreadSelect,
    /// A model, account or menu item chosen.
    Select,
    MenuOpen,
    Toggle,
    NewThread,
    /// A thread deleted or archived, a panel closed.
    Removed,
    Sent,
    ReplyStarted,
    ReplyDone,
    Copied,
    ApprovalNeeded,
    UploadDone,
    WorkerDone,
    FirstSave,
    Error,
    Cancelled,
    MicStart,
    MicStop,
    DictationDone,
    PanelOpen,
    PanelClose,
    TabSwitch,
    DialogOpen,
    Confirm,
    Deleted,
}

impl Sound {
    fn bytes(self) -> &'static [u8] {
        match self {
            Sound::ThreadSelect | Sound::Select => include_bytes!("../../../assets/sounds/soft/select.wav"),
            Sound::MenuOpen => include_bytes!("../../../assets/sounds/soft/menu_open.wav"),
            Sound::Toggle => include_bytes!("../../../assets/sounds/soft/toggle.wav"),
            Sound::NewThread => include_bytes!("../../../assets/sounds/soft/new_thread.wav"),
            Sound::Removed | Sound::Cancelled => include_bytes!("../../../assets/sounds/soft/remove.wav"),
            Sound::Sent => include_bytes!("../../../assets/sounds/soft/sent.wav"),
            Sound::Copied => include_bytes!("../../../assets/sounds/soft/copied.wav"),
            Sound::ReplyStarted => include_bytes!("../../../assets/sounds/soft/reply_started.wav"),
            Sound::ReplyDone => include_bytes!("../../../assets/sounds/soft/reply_done.wav"),
            Sound::ApprovalNeeded => include_bytes!("../../../assets/sounds/soft/attention.wav"),
            Sound::UploadDone | Sound::WorkerDone | Sound::FirstSave => include_bytes!("../../../assets/sounds/soft/success.wav"),
            Sound::Error => include_bytes!("../../../assets/sounds/soft/error.wav"),
            Sound::MicStart => include_bytes!("../../../assets/sounds/soft/mic_start.wav"),
            Sound::MicStop => include_bytes!("../../../assets/sounds/soft/mic_stop.wav"),
            Sound::DictationDone => include_bytes!("../../../assets/sounds/soft/dictation_done.wav"),
            Sound::PanelOpen => include_bytes!("../../../assets/sounds/soft/panel_open.wav"),
            Sound::PanelClose => include_bytes!("../../../assets/sounds/soft/panel_close.wav"),
            Sound::TabSwitch => include_bytes!("../../../assets/sounds/soft/tab_switch.wav"),
            Sound::DialogOpen => include_bytes!("../../../assets/sounds/soft/dialog_open.wav"),
            Sound::Confirm => include_bytes!("../../../assets/sounds/soft/confirm.wav"),
            Sound::Deleted => include_bytes!("../../../assets/sounds/soft/delete.wav"),
        }
    }
}

fn load_once() {
    if !LOADED.swap(true, Ordering::Relaxed) {
        let preferences = crate::store::load_preferences();
        ENABLED.store(preferences.ui_sounds, Ordering::Relaxed);
        VOLUME.store(preferences.ui_volume.unwrap_or(DEFAULT_VOLUME).min(100), Ordering::Relaxed);
    }
}

pub fn is_enabled() -> bool {
    load_once();
    ENABLED.load(Ordering::Relaxed)
}

pub fn volume() -> u8 {
    load_once();
    VOLUME.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    load_once();
    let mut preferences = crate::store::load_preferences();
    preferences.ui_sounds = on;
    crate::store::save_preferences(&preferences);
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn set_volume(percent: u8) {
    load_once();
    let percent = percent.min(100);
    let mut preferences = crate::store::load_preferences();
    preferences.ui_volume = Some(percent);
    crate::store::save_preferences(&preferences);
    VOLUME.store(percent, Ordering::Relaxed);
}

/// Plays a sound without waiting; does nothing when sounds are off.
pub fn play(sound: Sound) {
    if is_enabled() && !is_quick_repeat(sound, Instant::now()) {
        queue(sound);
    }
}

/// Plays a sound even when sounds are off (the Test button).
pub fn test() {
    load_once();
    queue(Sound::ReplyDone);
}

/// True when the same sound played within `REPEAT_GAP`; remembers this play otherwise.
fn is_quick_repeat(sound: Sound, now: Instant) -> bool {
    let mut last = LAST_PLAYED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let repeat = last.is_some_and(|(last_sound, at)| last_sound == sound && now.duration_since(at) < REPEAT_GAP);
    if !repeat {
        *last = Some((sound, now));
    }
    repeat
}

fn queue(sound: Sound) {
    let player = PLAYER.get_or_init(|| Mutex::new(start_audio_thread()));
    if let Ok(sender) = player.lock() {
        let _ = sender.send((sound, VOLUME.load(Ordering::Relaxed)));
    }
}

fn start_audio_thread() -> Sender<(Sound, u8)> {
    let (sender, receiver) = channel::<(Sound, u8)>();
    std::thread::Builder::new()
        .name("ui-sounds".into())
        .spawn(move || {
            let Ok((_stream, handle)) = voice::open_output_stream() else { return };
            while let Ok((sound, volume)) = receiver.recv() {
                play_on(&handle, sound, volume);
            }
        })
        .ok();
    sender
}

fn play_on(handle: &rodio::OutputStreamHandle, sound: Sound, volume: u8) {
    let Ok(sink) = rodio::Sink::try_new(handle) else { return };
    let Ok(decoder) = rodio::Decoder::new(Cursor::new(sound.bytes())) else { return };
    sink.set_volume(f32::from(volume) / 100.0);
    sink.append(decoder);
    sink.detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_decodes() {
        let all = [
            Sound::ThreadSelect, Sound::Select, Sound::MenuOpen, Sound::Toggle, Sound::NewThread, Sound::Removed, Sound::Sent, Sound::ReplyStarted,
            Sound::ReplyDone, Sound::Copied, Sound::ApprovalNeeded, Sound::UploadDone, Sound::WorkerDone, Sound::FirstSave, Sound::Error, Sound::Cancelled,
            Sound::MicStart, Sound::MicStop, Sound::DictationDone, Sound::PanelOpen, Sound::PanelClose, Sound::TabSwitch, Sound::DialogOpen,
            Sound::Confirm, Sound::Deleted,
        ];
        for sound in all {
            assert!(rodio::Decoder::new(Cursor::new(sound.bytes())).is_ok(), "{sound:?} does not decode");
        }
    }

    #[test]
    fn a_quick_repeat_of_the_same_sound_is_dropped() {
        let start = Instant::now();
        assert!(!is_quick_repeat(Sound::Toggle, start));
        assert!(is_quick_repeat(Sound::Toggle, start + Duration::from_millis(20)));
        assert!(!is_quick_repeat(Sound::Copied, start + Duration::from_millis(30)));
        assert!(!is_quick_repeat(Sound::Toggle, start + Duration::from_millis(500)));
    }
}
