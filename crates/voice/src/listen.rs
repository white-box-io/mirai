//! Dictation: record from the default microphone with cpal, then run whisper.cpp on the recording.
//! The recording stays in memory and in one temp file that is deleted after the run.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use cpal::SampleFormat;
use cpal::traits::{DeviceTrait as _,StreamTrait as _};

use crate::catalog::{Kind, find, find_file, installed};
use crate::config::load;
use crate::process::{command, temp_file};
use crate::wav;

#[derive(Clone, PartialEq, Debug)]
pub enum ListenState {
    Idle,
    Listening,
    Transcribing,
    Failed(String),
}

static STATE: Mutex<ListenState> = Mutex::new(ListenState::Idle);
static STOP: AtomicBool = AtomicBool::new(false);
static RESULT: Mutex<Option<String>> = Mutex::new(None);

fn set_state(state: ListenState) {
    if let Ok(mut current) = STATE.lock() {
        *current = state;
    }
}

/// Loudness of the latest microphone chunk, 0..=1000 (peak × 1000).
static LEVEL: AtomicU32 = AtomicU32::new(0);

fn remember_level(chunk: &[f32]) {
    let peak = chunk.iter().fold(0f32, |loudest, sample| loudest.max(sample.abs()));
    LEVEL.store((peak.min(1.0) * 1000.0) as u32, Ordering::Relaxed);
}

/// How loud the microphone is right now, 0.0 to 1.0. Zero when not recording.
pub fn input_level() -> f32 {
    if listen_state() == ListenState::Listening { LEVEL.load(Ordering::Relaxed) as f32 / 1000.0 } else { 0.0 }
}

pub fn listen_state() -> ListenState {
    STATE.lock().map(|state| state.clone()).unwrap_or(ListenState::Idle)
}

/// The text of the last finished dictation, once. None until a recording was transcribed.
pub fn take_dictation() -> Option<String> {
    RESULT.lock().ok().and_then(|mut result| result.take())
}

/// Starts recording on a thread of its own. Does nothing when voice is off or already recording.
pub fn start_listening() {
    if !load().enabled || matches!(listen_state(), ListenState::Listening | ListenState::Transcribing) {
        return;
    }
    STOP.store(false, Ordering::SeqCst);
    set_state(ListenState::Listening);
    std::thread::spawn(|| {
        let outcome = record_until_stopped().and_then(|(samples, channels, rate)| {
            set_state(ListenState::Transcribing);
            transcribe(&wav::to_mono_16k(&samples, channels, rate))
        });
        match outcome {
            Ok(words) => {
                if let Ok(mut result) = RESULT.lock() {
                    *result = Some(words);
                }
                set_state(ListenState::Idle);
            }
            Err(error) => set_state(ListenState::Failed(format!("{error:#}"))),
        }
    });
}

/// Ends the recording; the text arrives through `take_dictation`.
pub fn stop_listening_and_transcribe() {
    STOP.store(true, Ordering::SeqCst);
}

/// (samples, channels, sample rate)
fn record_until_stopped() -> Result<(Vec<f32>, usize, u32)> {
    let device = crate::devices::find_input(load().input_device.as_deref()).context("no microphone found")?;
    let supported = device.default_input_config().context("cannot read the microphone settings")?;
    let (channels, rate, format) = (supported.channels() as usize, supported.sample_rate().0, supported.sample_format());
    let config = supported.config();
    let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
    let on_error = |error| eprintln!("microphone: {error}");
    let sink = samples.clone();
    let push = move |converted: &mut dyn Iterator<Item = f32>| {
        if let Ok(mut buffer) = sink.lock() {
            let start = buffer.len();
            buffer.extend(converted);
            remember_level(&buffer[start..]);
        }
    };
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(&config, move |data: &[f32], _| push(&mut data.iter().copied()), on_error, None),
        SampleFormat::I16 => device.build_input_stream(&config, move |data: &[i16], _| push(&mut data.iter().map(|sample| f32::from(*sample) / 32768.0)), on_error, None),
        SampleFormat::U16 => device.build_input_stream(&config, move |data: &[u16], _| push(&mut data.iter().map(|sample| (f32::from(*sample) - 32768.0) / 32768.0)), on_error, None),
        other => bail!("microphone format {other:?} is not supported"),
    }
    .context("cannot open the microphone")?;
    stream.play()?;
    while !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    drop(stream);
    let recorded = samples.lock().map(|buffer| buffer.clone()).unwrap_or_default();
    Ok((recorded, channels, rate))
}

fn transcribe(samples: &[f32]) -> Result<String> {
    if samples.len() < (wav::WHISPER_RATE / 2) as usize {
        bail!("nothing was recorded");
    }
    if is_silent(samples) {
        bail!("no speech heard; check the microphone");
    }
    let config = load();
    let engine = find("whisper-engine").filter(|item| installed(item)).context("download whisper.cpp in Settings, Voice")?;
    let model = find(&config.whisper_model).filter(|item| item.kind == Kind::WhisperModel && installed(item)).context("download and pick a whisper model in Settings, Voice")?;
    let program = find_file(&engine.folder(), "whisper-cli.exe").context("whisper-cli.exe is missing; delete and download whisper.cpp again")?;
    let audio = temp_file("dictation", "wav");
    std::fs::write(&audio, wav::wav_bytes(samples))?;
    let output = command(&program).current_dir(program.parent().unwrap_or(&engine.folder())).arg("-m").arg(model.folder().join("model.bin")).arg("-f").arg(&audio).args(["-nt", "-np", "-t", "4"]).output();
    let _ = std::fs::remove_file(&audio);
    let output = output.context("whisper-cli.exe did not start")?;
    if !output.status.success() {
        bail!("whisper failed: {}", String::from_utf8_lossy(&output.stderr).lines().last().unwrap_or("unknown error"));
    }
    Ok(clean_transcript(&String::from_utf8_lossy(&output.stdout)))
}

/// whisper invents words ("you", "Thank you.") for a silent recording, so silence never reaches it.
fn is_silent(samples: &[f32]) -> bool {
    const QUIETEST_SPEECH: f32 = 0.02;
    samples.iter().all(|sample| sample.abs() < QUIETEST_SPEECH)
}

/// whisper prints one line per segment; join them and drop sound tags like [BLANK_AUDIO].
pub(crate) fn clean_transcript(raw: &str) -> String {
    raw.lines().map(str::trim).filter(|line| !line.is_empty() && !(line.starts_with('[') && line.ends_with(']'))).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_segments_and_drops_tags() {
        assert_eq!(clean_transcript("  Hello there.\n [BLANK_AUDIO]\n second line \n"), "Hello there. second line");
    }

    #[test]
    fn silence_is_not_sent_to_whisper() {
        assert!(is_silent(&[0.001, -0.004, 0.0]));
        assert!(!is_silent(&[0.001, 0.3, -0.2]));
    }
}
