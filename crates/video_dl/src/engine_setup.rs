//! First-use setup: yt-dlp.exe and ffmpeg.exe go to `~/.mirai/tools`. Also the engine update.

use anyhow::{Context as _, Result, bail};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use crate::process::hidden_command;

const YT_DLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG_URL: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip";

pub fn tools_dir() -> PathBuf {
    paths::mirai_dir().join("tools")
}

pub fn yt_dlp_path() -> PathBuf {
    tools_dir().join("yt-dlp.exe")
}

pub fn ffmpeg_path() -> PathBuf {
    tools_dir().join("ffmpeg.exe")
}

pub fn is_ready() -> bool {
    yt_dlp_path().is_file() && ffmpeg_path().is_file()
}

#[derive(Clone, Debug, PartialEq)]
pub struct SetupProgress {
    pub step: &'static str,
    pub percent: u32,
}

/// Two steps share the bar: yt-dlp is 0-30 percent, ffmpeg is 30-100.
fn overall_percent(first_step: bool, step_percent: u32) -> u32 {
    if first_step { step_percent * 30 / 100 } else { 30 + step_percent * 70 / 100 }
}

fn download_file(url: &str, destination: &Path, mut on_percent: impl FnMut(u32)) -> Result<()> {
    let response = ureq::get(url).call().with_context(|| format!("could not download {url}"))?;
    let total: u64 = response.header("Content-Length").and_then(|length| length.parse().ok()).unwrap_or(0);
    let mut reader = response.into_reader();
    let partial = destination.with_extension("part");
    let mut file = std::fs::File::create(&partial)?;
    let mut buffer = [0u8; 64 * 1024];
    let (mut received, mut last_percent) = (0u64, 101u32);
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])?;
        received += count as u64;
        let percent = if total > 0 { (received * 100 / total).min(100) as u32 } else { 0 };
        if percent != last_percent {
            last_percent = percent;
            on_percent(percent);
        }
    }
    drop(file);
    std::fs::rename(&partial, destination)?;
    Ok(())
}

fn extract_ffmpeg(zip_file: &Path, destination: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip_file)?)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.name()?.ends_with("/bin/ffmpeg.exe") {
            let mut output = std::fs::File::create(destination)?;
            std::io::copy(&mut entry, &mut output)?;
            return Ok(());
        }
    }
    bail!("ffmpeg.exe was not found inside the downloaded archive")
}

fn runs(program: &Path, flag: &str) -> bool {
    hidden_command(program).arg(flag).output().map(|output| output.status.success()).unwrap_or(false)
}

/// Downloads whatever is missing, then checks both tools start.
pub fn setup(mut on_progress: impl FnMut(SetupProgress)) -> Result<()> {
    std::fs::create_dir_all(tools_dir())?;
    if !yt_dlp_path().is_file() {
        download_file(YT_DLP_URL, &yt_dlp_path(), |percent| on_progress(SetupProgress { step: "Downloading yt-dlp", percent: overall_percent(true, percent) }))?;
    }
    if !ffmpeg_path().is_file() {
        let zip_file = tools_dir().join("ffmpeg.zip");
        download_file(FFMPEG_URL, &zip_file, |percent| on_progress(SetupProgress { step: "Downloading ffmpeg", percent: overall_percent(false, percent * 9 / 10) }))?;
        on_progress(SetupProgress { step: "Unpacking ffmpeg", percent: 95 });
        extract_ffmpeg(&zip_file, &ffmpeg_path())?;
        let _ = std::fs::remove_file(&zip_file);
    }
    if !runs(&yt_dlp_path(), "--version") {
        let _ = std::fs::remove_file(yt_dlp_path());
        bail!("yt-dlp did not start after download");
    }
    if !runs(&ffmpeg_path(), "-version") {
        let _ = std::fs::remove_file(ffmpeg_path());
        bail!("ffmpeg did not start after download");
    }
    on_progress(SetupProgress { step: "Ready", percent: 100 });
    Ok(())
}

pub fn version() -> Option<String> {
    let output = hidden_command(&yt_dlp_path()).arg("--version").output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// `yt-dlp -U`; returns its last line (up to date, or the new version).
pub fn update_engine() -> Result<String> {
    let output = hidden_command(&yt_dlp_path()).arg("-U").output()?;
    let text = String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        bail!("{}", crate::probe::plain_error(&text));
    }
    Ok(text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("Updated").trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn steps_share_one_bar() {
        assert_eq!(overall_percent(true, 100), 30);
        assert_eq!(overall_percent(false, 0), 30);
        assert_eq!(overall_percent(false, 100), 100);
    }
}
