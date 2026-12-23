//! Off-UI-thread audio analysis (duration + waveform peaks) and rodio playback controller.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rodio::{Decoder, OutputStream, Sink, Source as _};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::cache::{self, CachedAsset, FileStamp};

pub const WAVEFORM_BARS: usize = 140;

#[derive(Clone)]
pub struct AudioSummary {
    pub duration_secs: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub size_bytes: u64,
    pub peaks: Arc<Vec<f32>>,
}

/// Reads metadata and builds a normalized waveform envelope streamingly off the UI thread.
pub fn analyze_audio(path: &Path) -> Result<AudioSummary, String> {
    let stamp = FileStamp::read(path).map_err(|error| error.to_string())?;
    let size_bytes = stamp.size;
    if let Some(CachedAsset::AudioSummary { duration_secs, sample_rate, channels, peaks }) = cache::get(&stamp) {
        return Ok(AudioSummary { duration_secs, sample_rate, channels, size_bytes, peaks });
    }

    let file = File::open(path).map_err(|error| error.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|error| format!("Unsupported audio format: {error}"))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "No audio track found".to_string())?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(44_100);
    let channels = track.codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);
    let known_frames = track.codec_params.n_frames;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|error| format!("Cannot decode audio: {error}"))?;

    // Stream decoded packets into a fixed-size bucket accumulator so RAM stays tiny.
    let total_est_frames = known_frames.unwrap_or(sample_rate as u64 * 180).max(WAVEFORM_BARS as u64);
    let frames_per_bucket = (total_est_frames / WAVEFORM_BARS as u64).max(1);
    let mut buckets = vec![0.0_f32; WAVEFORM_BARS];
    let mut decoded_frames: u64 = 0;
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(err)) if err.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else {
            continue;
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count().max(1);
        let frames = decoded.frames();
        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        if buf.capacity() < decoded.capacity() {
            *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();
        for frame_idx in 0..frames {
            let mut peak = 0.0_f32;
            let base = frame_idx * ch;
            for c in 0..ch {
                if let Some(&s) = samples.get(base + c) {
                    peak = peak.max(s.abs());
                }
            }
            let bucket = ((decoded_frames + frame_idx as u64) / frames_per_bucket).min((WAVEFORM_BARS - 1) as u64) as usize;
            if peak > buckets[bucket] {
                buckets[bucket] = peak;
            }
        }
        decoded_frames += frames as u64;
    }

    let final_frames = known_frames.unwrap_or(decoded_frames).max(decoded_frames);
    let duration_secs = if sample_rate > 0 { final_frames as f64 / sample_rate as f64 } else { 0.0 };
    let normalized = normalize_peaks(&buckets);
    let peaks = Arc::new(normalized);

    cache::insert(
        stamp,
        CachedAsset::AudioSummary { duration_secs, sample_rate, channels, peaks: peaks.clone() },
    );

    Ok(AudioSummary { duration_secs, sample_rate, channels, size_bytes, peaks })
}

pub fn normalize_peaks(raw: &[f32]) -> Vec<f32> {
    let max_val = raw.iter().copied().fold(0.0_f32, f32::max);
    if max_val <= 0.0001 {
        return vec![0.12; raw.len()];
    }
    raw.iter().map(|&v| (v / max_val).clamp(0.08, 1.0)).collect()
}

pub enum AudioCmd {
    Play,
    Pause,
    Seek(f64),
    SetVolume(f32),
    SetSpeed(f32),
    Stop,
}

pub struct PlaybackState {
    pub playing: AtomicBool,
    pub position_ms: AtomicU64,
    pub speed_x100: AtomicU32,
    pub volume_pct: AtomicU32,
    pub error: Mutex<Option<String>>,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            playing: AtomicBool::new(false),
            position_ms: AtomicU64::new(0),
            speed_x100: AtomicU32::new(100),
            volume_pct: AtomicU32::new(100),
            error: Mutex::new(None),
        }
    }
}

static ACTIVE_PLAYER: OnceLock<Mutex<Option<(u64, Sender<AudioCmd>)>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn register_active(id: u64, tx: &Sender<AudioCmd>) {
    let lock = ACTIVE_PLAYER.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        if let Some((prev_id, prev_tx)) = guard.as_ref()
            && *prev_id != id
        {
            let _ = prev_tx.send(AudioCmd::Pause);
        }
        *guard = Some((id, tx.clone()));
    }
}

fn unregister_active(id: u64) {
    if let Some(lock) = ACTIVE_PLAYER.get()
        && let Ok(mut guard) = lock.lock()
        && guard.as_ref().is_some_and(|(active_id, _)| *active_id == id)
    {
        *guard = None;
    }
}

pub struct AudioController {
    id: u64,
    tx: Sender<AudioCmd>,
    pub state: Arc<PlaybackState>,
}

impl AudioController {
    pub fn spawn(path: PathBuf) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(PlaybackState::default());
        let worker_state = state.clone();
        std::thread::Builder::new()
            .name("mirai-audio".into())
            .spawn(move || run_audio_thread(id, path, rx, worker_state))
            .ok();
        Self { id, tx, state }
    }

    pub fn play(&self) {
        register_active(self.id, &self.tx);
        let _ = self.tx.send(AudioCmd::Play);
    }

    pub fn pause(&self) {
        let _ = self.tx.send(AudioCmd::Pause);
    }

    pub fn seek(&self, secs: f64) {
        self.state.position_ms.store((secs.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::Seek(secs.max(0.0)));
    }

    pub fn set_volume(&self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        self.state.volume_pct.store((clamped * 100.0).round() as u32, Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::SetVolume(clamped));
    }

    pub fn set_speed(&self, speed: f32) {
        let clamped = speed.clamp(0.5, 3.0);
        self.state.speed_x100.store((clamped * 100.0).round() as u32, Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::SetSpeed(clamped));
    }

    pub fn is_playing(&self) -> bool {
        self.state.playing.load(Ordering::Relaxed)
    }

    pub fn position_secs(&self) -> f64 {
        self.state.position_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn volume(&self) -> f32 {
        self.state.volume_pct.load(Ordering::Relaxed) as f32 / 100.0
    }

    pub fn speed(&self) -> f32 {
        self.state.speed_x100.load(Ordering::Relaxed) as f32 / 100.0
    }

    pub fn error(&self) -> Option<String> {
        self.state.error.lock().ok().and_then(|err| err.clone())
    }
}

impl Drop for AudioController {
    fn drop(&mut self) {
        unregister_active(self.id);
        let _ = self.tx.send(AudioCmd::Stop);
    }
}

fn open_sink_at(path: &Path, start_secs: f64, volume: f32, speed: f32, paused: bool) -> Result<(OutputStream, Sink), String> {
    let (stream, handle) = OutputStream::try_default().map_err(|error| format!("Audio device unavailable: {error}"))?;
    let sink = Sink::try_new(&handle).map_err(|error| format!("Failed to open audio sink: {error}"))?;
    let file = File::open(path).map_err(|error| error.to_string())?;
    let decoder = Decoder::new(BufReader::new(file)).map_err(|error| format!("Decode error: {error}"))?;
    sink.set_volume(volume);
    sink.set_speed(speed);
    if paused {
        sink.pause();
    }
    if start_secs > 0.05 {
        sink.append(decoder.skip_duration(Duration::from_secs_f64(start_secs)));
    } else {
        sink.append(decoder);
    }
    Ok((stream, sink))
}

fn run_audio_thread(id: u64, path: PathBuf, rx: Receiver<AudioCmd>, state: Arc<PlaybackState>) {
    let mut output: Option<(OutputStream, Sink)> = None;
    let mut base_pos_ms: u64 = 0;
    let mut volume = 1.0_f32;
    let mut speed = 1.0_f32;

    loop {
        let playing = state.playing.load(Ordering::Relaxed);
        let msg = if playing {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(cmd) => Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => break,
            }
        };

        if let Some(cmd) = msg {
            match cmd {
                AudioCmd::Play => {
                    if output.is_none() {
                        let start_secs = base_pos_ms as f64 / 1000.0;
                        match open_sink_at(&path, start_secs, volume, speed, false) {
                            Ok(pair) => {
                                if let Ok(mut err) = state.error.lock() {
                                    *err = None;
                                }
                                output = Some(pair);
                            }
                            Err(msg) => {
                                if let Ok(mut err) = state.error.lock() {
                                    *err = Some(msg);
                                }
                                state.playing.store(false, Ordering::Relaxed);
                                continue;
                            }
                        }
                    } else if let Some((_, sink)) = &output {
                        sink.play();
                    }
                    state.playing.store(true, Ordering::Relaxed);
                }
                AudioCmd::Pause => {
                    if let Some((_, sink)) = &output {
                        base_pos_ms = base_pos_ms.saturating_add(sink.get_pos().as_millis() as u64);
                        sink.pause();
                        // Recreate from base_pos_ms on next play if seeked cleanly; keep sink paused for instant resume.
                        output = None;
                    }
                    state.playing.store(false, Ordering::Relaxed);
                    state.position_ms.store(base_pos_ms, Ordering::Relaxed);
                }
                AudioCmd::Seek(secs) => {
                    base_pos_ms = (secs * 1000.0) as u64;
                    state.position_ms.store(base_pos_ms, Ordering::Relaxed);
                    let was_playing = state.playing.load(Ordering::Relaxed);
                    if let Some((_, sink)) = &output {
                        if sink.try_seek(Duration::from_secs_f64(secs)).is_ok() {
                            // `try_seek` keeps `sink.get_pos()` near the target position.
                            base_pos_ms = 0;
                            continue;
                        }
                    }
                    output = None;
                    if was_playing {
                        if let Ok(pair) = open_sink_at(&path, secs, volume, speed, false) {
                            output = Some(pair);
                        } else {
                            state.playing.store(false, Ordering::Relaxed);
                        }
                    }
                }
                AudioCmd::SetVolume(v) => {
                    volume = v;
                    if let Some((_, sink)) = &output {
                        sink.set_volume(volume);
                    }
                }
                AudioCmd::SetSpeed(s) => {
                    speed = s;
                    if let Some((_, sink)) = &output {
                        sink.set_speed(speed);
                    }
                }
                AudioCmd::Stop => {
                    drop(output.take());
                    state.playing.store(false, Ordering::Relaxed);
                    break;
                }
            }
        }

        if state.playing.load(Ordering::Relaxed)
            && let Some((_, sink)) = &output
        {
            if sink.empty() {
                drop(output.take());
                base_pos_ms = 0;
                state.playing.store(false, Ordering::Relaxed);
                state.position_ms.store(0, Ordering::Relaxed);
                unregister_active(id);
            } else {
                let pos_ms = base_pos_ms.saturating_add(sink.get_pos().as_millis() as u64);
                state.position_ms.store(pos_ms, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn normalizes_silent_and_active_peaks() {
        assert_eq!(normalize_peaks(&[0.0, 0.0, 0.0]), vec![0.12, 0.12, 0.12]);
        let scaled = normalize_peaks(&[0.0, 0.25, 0.5]);
        assert!((scaled[0] - 0.08).abs() < 0.001);
        assert!((scaled[1] - 0.5).abs() < 0.001);
        assert!((scaled[2] - 1.0).abs() < 0.001);
    }

    #[::core::prelude::v1::test]
    fn analyzes_real_wav_file() {
        let path = std::env::temp_dir().join("mirai_media_view_audio_test.wav");
        let sample_rate: u32 = 8000;
        let num_samples: u32 = 4000;
        let data_bytes = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let sample = ((i as f32 * 0.2).sin() * 16000.0) as i16;
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&path, &wav).expect("write test wav");
        let summary = analyze_audio(&path).expect("analyze test wav");
        assert_eq!(summary.sample_rate, 8000);
        assert_eq!(summary.channels, 1);
        assert!((summary.duration_secs - 0.5).abs() < 0.05);
        assert_eq!(summary.peaks.len(), WAVEFORM_BARS);
        cache::invalidate_path(&path);
        let _ = std::fs::remove_file(&path);
    }
}
