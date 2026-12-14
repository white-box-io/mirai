//! Runs one yt-dlp download, streams its progress, and can be cancelled.

use anyhow::{Result, bail};
use std::io::{BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::formats::{Container, Quality, format_arguments};
use crate::probe::plain_error;
use crate::process::hidden_command;
use crate::progress::{PROGRESS_TEMPLATE, Progress, parse_progress_line};

const FILE_MARKER: &str = "MIRAIFILE|";

#[derive(Clone, Debug)]
pub struct DownloadRequest {
    pub url: String,
    pub folder: PathBuf,
    pub quality: Quality,
    pub container: Container,
    pub whole_playlist: bool,
    pub browser_cookies: bool,
}

/// Shared by the window (Cancel) and the worker thread (the download).
#[derive(Clone, Default)]
pub struct DownloadHandle {
    cancelled: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl DownloadHandle {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            kill_tree(child);
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// yt-dlp starts ffmpeg; killing only the parent would leave ffmpeg running.
fn kill_tree(child: &mut Child) {
    let _ = hidden_command(Path::new("taskkill")).args(["/T", "/F", "/PID", &child.id().to_string()]).output();
    let _ = child.kill();
}

pub fn build_arguments(request: &DownloadRequest, ffmpeg_folder: &Path) -> Vec<String> {
    let template = if request.whole_playlist { "%(playlist_title|)s/%(title).150B [%(id)s].%(ext)s" } else { "%(title).150B [%(id)s].%(ext)s" };
    let mut arguments: Vec<String> = ["--newline", "--progress", "--no-warnings", "--windows-filenames"].map(String::from).to_vec();
    arguments.extend(["--progress-template".into(), PROGRESS_TEMPLATE.into()]);
    arguments.extend(["--print".into(), format!("after_move:{FILE_MARKER}%(filepath)s")]);
    arguments.extend(["--ffmpeg-location".into(), ffmpeg_folder.display().to_string()]);
    arguments.extend(["-P".into(), request.folder.display().to_string(), "-o".into(), template.into()]);
    arguments.push(if request.whole_playlist { "--yes-playlist" } else { "--no-playlist" }.into());
    arguments.extend(format_arguments(request.quality, request.container));
    if request.browser_cookies {
        arguments.extend(["--cookies-from-browser".into(), "edge".into()]);
    }
    arguments.extend(["--".into(), request.url.clone()]);
    arguments
}

/// Blocks until done. Returns the saved files. `on_progress` is called for every progress line.
pub fn run_download(yt_dlp: &Path, ffmpeg: &Path, request: &DownloadRequest, handle: &DownloadHandle, mut on_progress: impl FnMut(Progress)) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(&request.folder)?;
    let ffmpeg_folder = ffmpeg.parent().unwrap_or(Path::new("."));
    let mut child = hidden_command(yt_dlp).args(build_arguments(request, ffmpeg_folder)).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null()).spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");
    *handle.child.lock().unwrap() = Some(child);
    if handle.is_cancelled() {
        handle.cancel();
    }
    let error_reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let mut files = Vec::new();
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Some(path) = line.strip_prefix(FILE_MARKER) {
            files.push(PathBuf::from(path.trim()));
        } else if let Some(progress) = parse_progress_line(&line) {
            on_progress(progress);
        }
    }
    let status = handle.child.lock().unwrap().take().map(|mut child| child.wait());
    let error_text = error_reader.join().unwrap_or_default();
    if handle.is_cancelled() {
        bail!("Cancelled");
    }
    match status {
        Some(Ok(status)) if status.success() => Ok(files),
        _ => bail!("{}", plain_error(&error_text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> DownloadRequest {
        DownloadRequest { url: "https://example.com/v".into(), folder: "C:/Videos".into(), quality: Quality::P720, container: Container::Mp4, whole_playlist: false, browser_cookies: true }
    }

    #[::core::prelude::v1::test]
    fn arguments_hold_the_choices() {
        let arguments = build_arguments(&request(), Path::new("C:/tools"));
        assert!(arguments.contains(&"--no-playlist".to_string()));
        assert!(arguments.windows(2).any(|pair| pair[0] == "--cookies-from-browser" && pair[1] == "edge"));
        assert_eq!(arguments.last().unwrap(), "https://example.com/v");
        assert!(arguments.iter().any(|argument| argument.contains("height<=720")));
    }

    #[::core::prelude::v1::test]
    fn playlist_goes_into_its_own_folder() {
        let mut playlist = request();
        playlist.whole_playlist = true;
        let arguments = build_arguments(&playlist, Path::new("C:/tools"));
        assert!(arguments.contains(&"--yes-playlist".to_string()));
        assert!(arguments.iter().any(|argument| argument.starts_with("%(playlist_title|)s/")));
    }
}
