//! `yt-dlp -J`: what is behind a link (title, thumbnail, length, playlist size).

use anyhow::{Result, bail};
use serde_json::Value;
use std::path::Path;

use crate::process::hidden_command;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct VideoInfo {
    pub title: String,
    pub thumbnail_url: Option<String>,
    pub duration_seconds: Option<u64>,
    pub uploader: Option<String>,
    pub max_height: Option<u32>,
    pub playlist_count: Option<usize>,
}

/// Prefers a jpg/png thumbnail (the window cannot show webp); yt-dlp lists the best one last.
fn pick_thumbnail(json: &Value) -> Option<String> {
    let from_list = json.get("thumbnails").and_then(Value::as_array).and_then(|list| {
        list.iter().rev().filter_map(|item| item.get("url").and_then(Value::as_str)).find(|url| {
            let path = url.split('?').next().unwrap_or(url).to_lowercase();
            path.ends_with(".jpg") || path.ends_with(".jpeg") || path.ends_with(".png")
        })
    });
    from_list.or_else(|| json.get("thumbnail").and_then(Value::as_str)).map(String::from)
}

fn first_entry_thumbnail(json: &Value) -> Option<String> {
    json.get("entries").and_then(Value::as_array).and_then(|entries| entries.iter().find_map(pick_thumbnail))
}

pub fn parse_probe_json(text: &str) -> Result<VideoInfo> {
    let json: Value = serde_json::from_str(text)?;
    let is_playlist = json.get("_type").and_then(Value::as_str) == Some("playlist");
    let max_height = json
        .get("formats")
        .and_then(Value::as_array)
        .and_then(|formats| formats.iter().filter_map(|format| format.get("height").and_then(Value::as_u64)).max())
        .map(|height| height as u32);
    let playlist_count = is_playlist.then(|| json.get("entries").and_then(Value::as_array).map(Vec::len).unwrap_or(0));
    Ok(VideoInfo {
        title: json.get("title").and_then(Value::as_str).unwrap_or("Untitled").to_string(),
        thumbnail_url: pick_thumbnail(&json).or_else(|| first_entry_thumbnail(&json)),
        duration_seconds: json.get("duration").and_then(Value::as_f64).map(|seconds| seconds as u64),
        uploader: json.get("uploader").or_else(|| json.get("channel")).and_then(Value::as_str).map(String::from),
        max_height,
        playlist_count,
    })
}

pub fn parse_flat_playlist_count(text: &str) -> Option<usize> {
    let json: Value = serde_json::from_str(text).ok()?;
    json.get("entries").and_then(Value::as_array).map(Vec::len)
}

/// Last `ERROR:` line of yt-dlp's stderr, without the prefix; plain text for the user.
pub fn plain_error(stderr: &str) -> String {
    let line = stderr.lines().rev().find(|line| line.contains("ERROR:")).unwrap_or_else(|| stderr.lines().last().unwrap_or("Something went wrong"));
    let message = line.split("ERROR:").last().unwrap_or(line).trim();
    message.split_once("] ").filter(|(prefix, _)| prefix.starts_with('[')).map(|(_, rest)| rest).unwrap_or(message).to_string()
}

/// True when the error looks like "sign in needed", so the window can offer browser cookies.
pub fn needs_login(message: &str) -> bool {
    let lower = message.to_lowercase();
    ["sign in", "log in", "login", "private", "cookies", "confirm you", "members-only", "authentication"].iter().any(|word| lower.contains(word))
}

fn run_json(yt_dlp: &Path, arguments: &[&str], url: &str, browser_cookies: bool) -> Result<String> {
    let mut command = hidden_command(yt_dlp);
    command.args(arguments);
    if browser_cookies {
        command.args(["--cookies-from-browser", "edge"]);
    }
    let output = command.arg("--").arg(url).output()?;
    if !output.status.success() {
        bail!("{}", plain_error(&String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn probe(yt_dlp: &Path, url: &str, browser_cookies: bool) -> Result<VideoInfo> {
    let text = run_json(yt_dlp, &["-J", "--no-playlist", "--no-warnings"], url, browser_cookies)?;
    let mut info = parse_probe_json(&text)?;
    if info.playlist_count.is_none() && url.contains("list=") {
        let flat = run_json(yt_dlp, &["-J", "--flat-playlist", "--yes-playlist", "--no-warnings"], url, browser_cookies).ok();
        info.playlist_count = flat.and_then(|text| parse_flat_playlist_count(&text)).filter(|count| *count > 1);
    }
    Ok(info)
}

/// Saves the thumbnail next to the temp files so the window can show it from disk.
pub fn fetch_thumbnail(url: &str) -> Result<std::path::PathBuf> {
    let folder = std::env::temp_dir().join("mirai-video-thumbs");
    std::fs::create_dir_all(&folder)?;
    let extension = if url.split('?').next().unwrap_or(url).to_lowercase().ends_with(".png") { "png" } else { "jpg" };
    let file = folder.join(format!("{:x}.{extension}", url.bytes().fold(0u64, |hash, byte| hash.wrapping_mul(31).wrapping_add(u64::from(byte)))));
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut ureq::get(url).call()?.into_reader().take(5_000_000), &mut bytes)?;
    std::fs::write(&file, bytes)?;
    Ok(file)
}

use std::io::Read as _;

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn video_json_is_parsed() {
        let text = r#"{"title":"Me at the zoo","duration":19.0,"uploader":"jawed","thumbnail":"https://x/a.webp",
            "thumbnails":[{"url":"https://x/a.jpg?q=1"},{"url":"https://x/b.webp"}],
            "formats":[{"height":null},{"height":360},{"height":720}]}"#;
        let info = parse_probe_json(text).unwrap();
        assert_eq!(info.title, "Me at the zoo");
        assert_eq!(info.duration_seconds, Some(19));
        assert_eq!(info.max_height, Some(720));
        assert_eq!(info.thumbnail_url.as_deref(), Some("https://x/a.jpg?q=1"));
        assert_eq!(info.playlist_count, None);
    }

    #[::core::prelude::v1::test]
    fn playlist_json_counts_entries() {
        let text = r#"{"_type":"playlist","title":"Mix","entries":[{"title":"a","thumbnail":"https://x/1.jpg"},{"title":"b"}]}"#;
        let info = parse_probe_json(text).unwrap();
        assert_eq!(info.playlist_count, Some(2));
        assert_eq!(info.thumbnail_url.as_deref(), Some("https://x/1.jpg"));
    }

    #[::core::prelude::v1::test]
    fn errors_are_plain() {
        let stderr = "WARNING: x\nERROR: [youtube] abc: Private video. Sign in if you've been granted access\n";
        assert_eq!(plain_error(stderr), "abc: Private video. Sign in if you've been granted access");
        assert!(needs_login(&plain_error(stderr)));
        assert!(!needs_login("HTTP Error 404: Not Found"));
    }
}
