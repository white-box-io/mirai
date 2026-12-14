//! Voice settings in `~/.mirai/voice.json`. The ElevenLabs key lives here in plain text, like the API keys
//! Mirai keeps in the OpenCode config. Never logged or shown (only a hint).

use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct VoiceConfig {
    /// Master switch. Off by default: no speaker buttons, no mic.
    pub enabled: bool,
    /// Read aloud with ElevenLabs instead of Piper.
    pub use_eleven: bool,
    /// Catalog id of the Piper voice.
    pub piper_voice: String,
    /// Catalog id of the whisper model.
    pub whisper_model: String,
    pub eleven_key: String,
    pub eleven_voice_id: String,
    pub eleven_voice_name: String,
    /// Threads whose replies are read aloud when they finish.
    pub read_threads: Vec<String>,
    /// Microphone name; None = system default.
    pub input_device: Option<String>,
    /// Speaker name; None = system default.
    pub output_device: Option<String>,
}

fn config_path() -> std::path::PathBuf {
    paths::mirai_dir().join("voice.json")
}

pub fn load() -> VoiceConfig {
    std::fs::read_to_string(config_path()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save(config: &VoiceConfig) {
    let _ = std::fs::create_dir_all(paths::mirai_dir());
    if let Ok(text) = serde_json::to_string_pretty(config) {
        let _ = std::fs::write(config_path(), text);
    }
    if let Ok(mut cache) = CACHE.lock() {
        *cache = None;
    }
}

static CACHE: std::sync::Mutex<Option<(std::time::Instant, VoiceConfig)>> = std::sync::Mutex::new(None);

/// The config for code that runs every frame: read from disk at most every two seconds.
fn cached() -> VoiceConfig {
    let Ok(mut cache) = CACHE.lock() else { return load() };
    match cache.as_ref() {
        Some((read_at, config)) if read_at.elapsed() < std::time::Duration::from_secs(2) => config.clone(),
        _ => {
            let config = load();
            *cache = Some((std::time::Instant::now(), config.clone()));
            config
        }
    }
}

/// Cheap enough to call while drawing.
pub fn is_enabled() -> bool {
    cached().enabled
}

pub fn thread_reads(thread_id: &str) -> bool {
    let config = cached();
    config.enabled && config.read_threads.iter().any(|id| id == thread_id)
}

pub fn set_thread_reading(thread_id: &str, on: bool) {
    let mut config = load();
    config.read_threads.retain(|id| id != thread_id);
    if on {
        config.read_threads.push(thread_id.to_string());
    }
    save(&config);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_means_everything_off() {
        let config: VoiceConfig = serde_json::from_str("{}").unwrap();
        assert!(!config.enabled && !config.use_eleven && config.read_threads.is_empty());
    }

    #[test]
    fn old_config_without_devices_loads_as_default() {
        let config: VoiceConfig = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert!(config.input_device.is_none() && config.output_device.is_none());
    }

    #[test]
    fn device_choice_round_trips() {
        let config = VoiceConfig { input_device: Some("Mic".into()), output_device: Some("Headset".into()), ..Default::default() };
        let back: VoiceConfig = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(config, back);
    }

    #[test]
    fn round_trips() {
        let config = VoiceConfig { enabled: true, piper_voice: "piper-lessac".into(), ..Default::default() };
        let back: VoiceConfig = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(config, back);
    }
}
