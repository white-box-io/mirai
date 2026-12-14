//! Reading aloud: Piper (local) or ElevenLabs, then play the file.

use std::io::Write as _;
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};

use crate::catalog::{Kind, find, find_file, installed};
use crate::config::{VoiceConfig, load};
use crate::process::{command, temp_file};
use crate::{eleven, player, text};

static SPEAKING: AtomicBool = AtomicBool::new(false);
static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

pub fn is_speaking() -> bool {
    SPEAKING.load(Ordering::SeqCst)
}

pub fn last_error() -> String {
    LAST_ERROR.lock().map(|text| text.clone()).unwrap_or_default()
}

/// Says the reply aloud on a thread of its own. Does nothing when voice is off. A second call replaces the first.
pub fn speak_in_background(markdown: &str) {
    let config = load();
    let words = text::plain_speech(markdown);
    if !config.enabled || words.is_empty() {
        return;
    }
    player::stop_playing();
    std::thread::spawn(move || {
        SPEAKING.store(true, Ordering::SeqCst);
        let outcome = speak(&config, &words);
        if let Ok(mut last) = LAST_ERROR.lock() {
            *last = outcome.err().map(|error| format!("{error:#}")).unwrap_or_default();
        }
        SPEAKING.store(false, Ordering::SeqCst);
    });
}

fn speak(config: &VoiceConfig, words: &str) -> Result<()> {
    let audio = if config.use_eleven {
        if config.eleven_key.is_empty() || config.eleven_voice_id.is_empty() {
            bail!("pick an ElevenLabs voice in Settings, Voice");
        }
        let audio = temp_file("speech", "mp3");
        eleven::synthesize(words, &config.eleven_key, &config.eleven_voice_id, &audio)?;
        audio
    } else {
        let audio = temp_file("speech", "wav");
        piper_to_file(&config.piper_voice, words, &audio)?;
        audio
    };
    let played = player::play_file(&audio);
    let _ = std::fs::remove_file(&audio);
    played
}

fn piper_to_file(voice_id: &str, words: &str, output: &std::path::Path) -> Result<()> {
    let engine = find("piper-engine").filter(|item| installed(item)).context("download Piper in Settings, Voice")?;
    let voice = find(voice_id).filter(|item| item.kind == Kind::PiperVoice && installed(item)).context("download and pick a Piper voice in Settings, Voice")?;
    let program = find_file(&engine.folder(), "piper.exe").context("piper.exe is missing; delete and download Piper again")?;
    let mut child = command(&program)
        .arg("--model")
        .arg(voice.folder().join("voice.onnx"))
        .arg("--output_file")
        .arg(output)
        .current_dir(program.parent().unwrap_or(&engine.folder()))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("piper.exe did not start")?;
    child.stdin.take().context("no stdin")?.write_all(words.replace('\n', " ").as_bytes())?;
    let result = child.wait_with_output()?;
    if !result.status.success() {
        bail!("piper failed: {}", String::from_utf8_lossy(&result.stderr).lines().last().unwrap_or("unknown error"));
    }
    Ok(())
}
