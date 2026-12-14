//! Needs internet. Run: cargo test -p video_dl --test end_to_end -- --ignored --nocapture

use video_dl::download::{DownloadHandle, DownloadRequest, run_download};
use video_dl::engine_setup::{ffmpeg_path, setup, version, yt_dlp_path};
use video_dl::formats::{Container, Quality};
use video_dl::probe::probe;

const TEST_VIDEO: &str = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

#[test]
#[ignore]
fn setup_probe_and_download_a_short_video() {
    setup(|progress| println!("setup: {} {}%", progress.step, progress.percent)).expect("setup");
    println!("yt-dlp version {:?}", version());
    let info = probe(&yt_dlp_path(), TEST_VIDEO, false).expect("probe");
    println!("probe: {info:?}");
    assert!(!info.title.is_empty());

    let folder = tempfile::tempdir().unwrap();
    let request = DownloadRequest { url: TEST_VIDEO.into(), folder: folder.path().to_path_buf(), quality: Quality::P480, container: Container::Mp4, whole_playlist: false, browser_cookies: false };
    let mut last_percent = 0.0;
    let files = run_download(&yt_dlp_path(), &ffmpeg_path(), &request, &DownloadHandle::default(), |progress| last_percent = progress.percent).expect("download");
    println!("files: {files:?}, last percent {last_percent}");
    assert!(!files.is_empty());
    assert!(files[0].is_file() && std::fs::metadata(&files[0]).unwrap().len() > 10_000);
}
