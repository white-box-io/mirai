//! Optional voice. Off until the user turns it on in Settings → Voice.
//! Reading aloud: Piper (local) or ElevenLabs. Dictation: whisper.cpp (local). Engines and models are
//! downloaded by the user into `~/.mirai/voice`. Everything runs in child processes; nothing loads at startup.

mod catalog;
mod config;
mod devices;
mod download;
mod eleven;
mod listen;
mod player;
mod process;
mod speak;
mod text;
mod wav;

pub use catalog::{Item, Kind, ITEMS, delete, find, installed, items_of_kind};
pub use config::{VoiceConfig, is_enabled, load, save, set_thread_reading, thread_reads};
pub use devices::{chosen_output_name, find_input, find_output, input_device_names, open_output_stream, output_device_names};
pub use download::{DownloadState, bytes_done, download_state, start_download};
pub use eleven::{ElevenVoice, eleven_voices, fetch_eleven_voices_in_background};
pub use listen::{ListenState, input_level, listen_state, start_listening, stop_listening_and_transcribe, take_dictation};
pub use player::stop_playing;
pub use speak::{is_speaking, last_error, speak_in_background};
pub use text::plain_speech;
