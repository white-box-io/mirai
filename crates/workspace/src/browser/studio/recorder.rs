//! Records the Browser pane to an MP4 from DevTools screencast frames (the page pushes a frame whenever it
//! changes; agent cursors and guides included). Each frame keeps its own timestamp, so ffmpeg plays them
//! back at the real speed. With a mockup style, every frame sits inside the iPhone frame.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use gpui_kit::*;
use serde_json::{Value, json};

use super::mockup::{self, Backdrop, Style};
use crate::MiraiWindow;
use crate::browser_engine::BrowserEngine;

const MAX_FPS: u32 = 30;
const DEFAULT_FPS: u32 = 30;
const MAX_LENGTH: Duration = Duration::from_secs(10 * 60);
const WRITE_PATIENCE: Duration = Duration::from_secs(5);
const MIN_LAST_FRAME: f64 = 0.04;

/// What the frame loop shares with `stop`.
#[derive(Clone)]
struct Capture {
    engine: Rc<BrowserEngine>,
    folder: PathBuf,
    timestamps: Rc<RefCell<Vec<f64>>>,
    last_arrival: Rc<Cell<Duration>>,
    writes_pending: Arc<AtomicUsize>,
    started: Instant,
    min_gap: f64,
}

struct Recording {
    capture: Capture,
    fps: u32,
    mockup: Option<Style>,
    _task: Task<()>,
    cleanup: RecordingCleanup,
}

/// Stops the screencast and removes the temporary frames unless `stop` took over the folder.
struct RecordingCleanup {
    engine: Rc<BrowserEngine>,
    folder: PathBuf,
    keep: Cell<bool>,
}

impl Drop for RecordingCleanup {
    fn drop(&mut self) {
        if self.keep.get() {
            return;
        }
        self.engine.stop_screencast();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

thread_local! {
    static RECORDING: RefCell<Option<Recording>> = const { RefCell::new(None) };
}

pub(crate) fn is_recording() -> bool {
    RECORDING.with(|recording| recording.borrow().is_some())
}

/// Acknowledges the frame (the page sends the next one only then) and saves it as the next file.
fn save_frame(event_json: &str, capture: &Capture) {
    let Ok(event) = serde_json::from_str::<Value>(event_json) else { return };
    if let Some(session_id) = event.get("sessionId") {
        capture.engine.devtools_call("Page.screencastFrameAck", json!({ "sessionId": session_id }), |_| {});
    }
    let Some(data) = event.get("data").and_then(Value::as_str).map(String::from) else { return };
    let timestamp = event.pointer("/metadata/timestamp").and_then(Value::as_f64).unwrap_or_else(|| capture.started.elapsed().as_secs_f64());
    let index = {
        let mut timestamps = capture.timestamps.borrow_mut();
        if timestamps.last().is_some_and(|last| timestamp - last < capture.min_gap) {
            return;
        }
        timestamps.push(timestamp);
        timestamps.len() - 1
    };
    capture.last_arrival.set(capture.started.elapsed());
    let (folder, writes_pending) = (capture.folder.clone(), capture.writes_pending.clone());
    writes_pending.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        use base64::Engine as _;
        if let Ok(jpeg) = base64::engine::general_purpose::STANDARD.decode(data) {
            let _ = std::fs::write(folder.join(format!("frame_{index:05}.jpg")), jpeg);
        }
        writes_pending.fetch_sub(1, Ordering::SeqCst);
    });
}

pub(crate) fn start(engine: Rc<BrowserEngine>, fps: u32, mockup: Option<Style>, cx: &mut Context<MiraiWindow>) -> Result<Value, String> {
    if is_recording() {
        return Err("already recording: call browser_record_stop first".into());
    }
    let fps = if fps == 0 { DEFAULT_FPS } else { fps.min(MAX_FPS) };
    let folder = std::env::temp_dir().join("mirai-recording").join(super::stamp().to_string());
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let capture = Capture {
        engine: engine.clone(),
        folder,
        timestamps: Rc::new(RefCell::new(Vec::new())),
        last_arrival: Rc::new(Cell::new(Duration::ZERO)),
        writes_pending: Arc::new(AtomicUsize::new(0)),
        started: Instant::now(),
        min_gap: 0.8 / fps as f64,
    };
    let (frames_sender, mut frames) = mpsc::unbounded();
    engine.start_screencast(frames_sender)?;
    let screencast = json!({ "format": "jpeg", "quality": 85, "everyNthFrame": 1 });
    engine.devtools_call("Page.startScreencast", screencast, |_| {});
    let task = {
        let capture = capture.clone();
        cx.spawn(async move |_, _| {
            while let Some(event_json) = frames.next().await {
                if capture.started.elapsed() > MAX_LENGTH {
                    break;
                }
                save_frame(&event_json, &capture);
            }
        })
    };
    RECORDING.with(|recording| {
        *recording.borrow_mut() = Some(Recording {
            capture: capture.clone(),
            fps,
            mockup,
            _task: task,
            cleanup: RecordingCleanup { engine, folder: capture.folder.clone(), keep: Cell::new(false) },
        });
    });
    Ok(json!({ "recording": true, "fps": fps, "max_minutes": MAX_LENGTH.as_secs() / 60 }))
}

/// Stops the screencast; the video is made on a worker thread and `reply` gets its path.
pub(crate) fn stop(reply: oneshot::Sender<Result<Value, String>>) {
    let Some(recording) = RECORDING.with(|recording| recording.borrow_mut().take()) else {
        let _ = reply.send(Err("not recording".into()));
        return;
    };
    let Recording { capture, fps, mockup, cleanup, .. } = recording;
    cleanup.keep.set(true);
    capture.engine.devtools_call("Page.stopScreencast", json!({}), |_| {});
    capture.engine.stop_screencast();
    let last_frame_lasted = capture.started.elapsed().saturating_sub(capture.last_arrival.get()).as_secs_f64().max(MIN_LAST_FRAME);
    let timestamps = capture.timestamps.borrow().clone();
    let (folder, writes_pending) = (capture.folder.clone(), capture.writes_pending.clone());
    std::thread::spawn(move || {
        let waited = Instant::now();
        while writes_pending.load(Ordering::SeqCst) > 0 && waited.elapsed() < WRITE_PATIENCE {
            std::thread::sleep(Duration::from_millis(50));
        }
        let made = make_video(&folder, &timestamps, last_frame_lasted, fps, mockup);
        let _ = std::fs::remove_dir_all(&folder);
        let _ = reply.send(made);
    });
}

fn frame_all_in_phone(folder: &Path, frame_count: usize, style: Style) -> Result<(), String> {
    for index in 0..frame_count {
        let jpeg = std::fs::read(folder.join(format!("frame_{index:05}.jpg"))).map_err(|error| error.to_string())?;
        let framed = mockup::frame_png(&jpeg, Backdrop::Dark, style)?;
        std::fs::write(folder.join(format!("framed_{index:05}.png")), framed).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// An ffmpeg concat list: every frame shows until the next frame's timestamp.
fn concat_list(frame_name: impl Fn(usize) -> String, timestamps: &[f64], last_frame_lasted: f64) -> String {
    let mut list = String::from("ffconcat version 1.0\n");
    for (index, timestamp) in timestamps.iter().enumerate() {
        let lasts = timestamps.get(index + 1).map_or(last_frame_lasted, |next| (next - timestamp).max(0.001));
        let _ = writeln!(list, "file '{}'\nduration {lasts:.4}", frame_name(index));
    }
    let _ = writeln!(list, "file '{}'", frame_name(timestamps.len() - 1));
    list
}

fn make_video(folder: &Path, timestamps: &[f64], last_frame_lasted: f64, fps: u32, mockup: Option<Style>) -> Result<Value, String> {
    if timestamps.is_empty() {
        return Err("no frames were captured: is a page open and visible in the Browser pane?".into());
    }
    if let Some(style) = mockup {
        frame_all_in_phone(folder, timestamps.len(), style)?;
    }
    let ffmpeg = ffmpeg_path().ok_or("ffmpeg was not found: install it or add it to PATH")?;
    let output = super::output_folder().join(format!("recording-{}.mp4", super::stamp()));
    let frame_name = |index: usize| if mockup.is_some() { format!("framed_{index:05}.png") } else { format!("frame_{index:05}.jpg") };
    let list_path = folder.join("frames.txt");
    std::fs::write(&list_path, concat_list(frame_name, timestamps, last_frame_lasted)).map_err(|error| error.to_string())?;
    let filter = format!("fps={fps},scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p");
    let mut command = Command::new(ffmpeg);
    command
        .args(["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i"])
        .arg(&list_path)
        .args(["-vf", &filter, "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-movflags", "+faststart"])
        .arg(&output);
    hide_window(&mut command);
    let finished = command.output().map_err(|error| error.to_string())?;
    if !finished.status.success() {
        return Err(format!("ffmpeg failed: {}", String::from_utf8_lossy(&finished.stderr).trim()));
    }
    let seconds = timestamps.last().unwrap_or(&0.) - timestamps[0] + last_frame_lasted;
    Ok(json!({ "path": output.display().to_string(), "seconds": (seconds * 10.).round() / 10., "frames": timestamps.len() }))
}

/// ffmpeg on PATH, else the usual `C:\ffmpeg\<build>\bin\ffmpeg.exe`.
pub(super) fn ffmpeg_path() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|folder| folder.join("ffmpeg.exe")).find(|candidate| candidate.is_file()));
    on_path.or_else(|| {
        let builds = std::fs::read_dir("C:/ffmpeg").ok()?;
        builds.flatten().map(|build| build.path().join("bin").join("ffmpeg.exe")).find(|candidate| candidate.is_file())
    })
}

pub(super) fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
}
