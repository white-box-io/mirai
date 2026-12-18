//! Records the whole Mirai window to an MP4 with ffmpeg's `ddagrab` (it reads what Windows shows on the GPU,
//! so GPU-drawn windows record cleanly, unlike gdigrab). Stopped by sending "q" to ffmpeg.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui_kit::{Context, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, GetWindowRect, SM_CYSCREEN, SM_CXSCREEN};

use super::recorder::{ffmpeg_path, hide_window};
use crate::MiraiWindow;
use crate::keymap::{RecordWindow, StopWindowRecording};

const FPS: u32 = 30;

struct WindowRecording {
    child: Child,
    output: PathBuf,
    started: Instant,
    keep_output: bool,
}

impl Drop for WindowRecording {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if !self.keep_output {
            let _ = std::fs::remove_file(&self.output);
        }
    }
}

static RECORDING: Mutex<Option<WindowRecording>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<WindowRecording>> {
    RECORDING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn is_recording() -> bool {
    lock().is_some()
}

/// Seconds since the recording started, for the title bar.
pub(crate) fn elapsed_seconds() -> Option<u64> {
    lock().as_ref().map(|recording| recording.started.elapsed().as_secs())
}

fn window_handle(window: &Window) -> Result<isize, String> {
    match HasWindowHandle::window_handle(window).map_err(|error| error.to_string())?.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get()),
        _ => Err("the window is not a Win32 window".into()),
    }
}

/// Left, top, width, height of the window on the screen: cut to the screen, sizes made even (ffmpeg needs it).
fn window_rect(window_handle: isize) -> Result<(i32, i32, i32, i32), String> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(window_handle as _, &mut rect) } == 0 {
        return Err("could not read the window position".into());
    }
    let (screen_width, screen_height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let (left, top) = (rect.left.max(0), rect.top.max(0));
    let width = (rect.right.min(screen_width) - left) / 2 * 2;
    let height = (rect.bottom.min(screen_height) - top) / 2 * 2;
    if width < 16 || height < 16 {
        return Err("the Mirai window is not on the main screen".into());
    }
    Ok((left, top, width, height))
}

pub(crate) fn start(window_handle: isize) -> Result<Value, String> {
    let mut slot = lock();
    if slot.is_some() {
        return Err("already recording the window: call window_record_stop first".into());
    }
    let ffmpeg = ffmpeg_path().ok_or("ffmpeg was not found: install it or add it to PATH")?;
    let (left, top, width, height) = window_rect(window_handle)?;
    let output = super::output_folder().join(format!("mirai-window-{}.mp4", super::stamp() / 1000));
    let source = format!("ddagrab=output_idx=0:framerate={FPS}:draw_mouse=0:offset_x={left}:offset_y={top}:video_size={width}x{height}");
    let mut command = Command::new(ffmpeg);
    command
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &source])
        .args(["-vf", "hwdownload,format=bgra,format=yuv420p", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-movflags", "+faststart"])
        .arg(&output)
        .stdin(Stdio::piped());
    hide_window(&mut command);
    let child = command.spawn().map_err(|error| format!("ffmpeg could not start: {error}"))?;
    *slot = Some(WindowRecording { child, output: output.clone(), started: Instant::now(), keep_output: false });
    Ok(json!({ "recording": true, "size": format!("{width}x{height}"), "path": output.display().to_string() }))
}

impl MiraiWindow {
    /// Starts the recording and makes the title bar redraw every second for its timer.
    pub(crate) fn start_window_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let started = start(window_handle(window)?)?;
        cx.spawn(async move |this, cx| {
            while is_recording() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
        .detach();
        cx.notify();
        Ok(started)
    }

    pub(crate) fn stop_window_recording(&mut self, done: impl FnOnce(Result<Value, String>) + Send + 'static, cx: &mut Context<Self>) {
        stop(done);
        cx.notify();
    }

    pub(crate) fn on_record_window(&mut self, _: &RecordWindow, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = self.start_window_recording(window, cx) {
            eprintln!("window recording: {error}");
        }
    }

    pub(crate) fn on_stop_window_recording(&mut self, _: &StopWindowRecording, _: &mut Window, cx: &mut Context<Self>) {
        self.stop_window_recording(|result| eprintln!("window recording: {result:?}"), cx);
    }
}

/// Tells ffmpeg to finish the file; waits for it on a worker thread and hands the result to `done`.
pub(crate) fn stop(done: impl FnOnce(Result<Value, String>) + Send + 'static) {
    let Some(mut recording) = lock().take() else {
        return done(Err("not recording the window".into()));
    };
    std::thread::spawn(move || {
        if let Some(mut input) = recording.child.stdin.take() {
            let _ = input.write_all(b"q");
        }
        let result = match recording.child.wait() {
            Ok(status) if status.success() && recording.output.is_file() => {
                recording.keep_output = true;
                Ok(json!({ "path": recording.output.display().to_string(), "seconds": recording.started.elapsed().as_secs() }))
            }
            Ok(status) => Err(format!("ffmpeg ended with {status}: the window video was not saved")),
            Err(error) => Err(error.to_string()),
        };
        done(result);
    });
}
