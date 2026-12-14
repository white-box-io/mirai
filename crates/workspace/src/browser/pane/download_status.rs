//! What state a download is in, the words for it, and the buttons' work: pause, resume, cancel and
//! "Show in folder".

use std::path::{Path, PathBuf};

use super::*;
use crate::window_notices::NoticeExt as _;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DownloadStatus {
    Running,
    Paused,
    Interrupted,
    Done,
    Failed,
}

pub(crate) fn download_status(download: &Download) -> DownloadStatus {
    match download.finished {
        Some(true) => DownloadStatus::Done,
        Some(false) => DownloadStatus::Failed,
        None if download.interrupted => DownloadStatus::Interrupted,
        None if download.paused => DownloadStatus::Paused,
        None => DownloadStatus::Running,
    }
}

fn progress_text(download: &Download) -> String {
    if download.total > 0 { format!("{}%", download.received * 100 / download.total) } else { format!("{} KB", download.received / 1024) }
}

/// "report.pdf  ·  42%", "report.pdf  ·  paused at 42%", "report.pdf  ·  interrupted at 42%".
pub(crate) fn download_status_label(name: &str, download: &Download) -> String {
    match download_status(download) {
        DownloadStatus::Done => format!("{name}  ·  done"),
        DownloadStatus::Failed => format!("{name}  ·  failed"),
        DownloadStatus::Paused => format!("{name}  ·  paused at {}", progress_text(download)),
        DownloadStatus::Interrupted => format!("{name}  ·  interrupted at {}", progress_text(download)),
        DownloadStatus::Running => format!("{name}  ·  {}", progress_text(download)),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RevealPlan {
    SelectFile(PathBuf),
    OpenFolder(PathBuf),
    Missing,
}

/// The file when it exists, else its folder, else nothing.
fn reveal_plan(path: &Path, exists: impl Fn(&Path) -> bool) -> RevealPlan {
    if exists(path) {
        return RevealPlan::SelectFile(path.to_path_buf());
    }
    match path.parent() {
        Some(folder) if exists(folder) => RevealPlan::OpenFolder(folder.to_path_buf()),
        _ => RevealPlan::Missing,
    }
}

/// The argument for `explorer.exe` that selects the file; Explorer wants backslashes.
fn explorer_select_argument(path: &Path) -> String {
    format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"))
}

fn select_in_explorer(path: &Path) {
    use std::os::windows::process::CommandExt as _;
    let _ = std::process::Command::new("explorer.exe").raw_arg(explorer_select_argument(path)).spawn();
}

fn open_folder_in_explorer(folder: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(folder).spawn();
}

impl MiraiWindow {
    pub(crate) fn browser_pause_download(&mut self, key: u64, cx: &mut Context<Self>) {
        if crate::browser_engine::features::pause_download(key) {
            self.browser_shared.downloads.iter_mut().filter(|download| download.key == key).for_each(|download| download.paused = true);
        }
        cx.notify();
    }

    /// Resume for a paused download and Retry for an interrupted one.
    pub(crate) fn browser_resume_download(&mut self, key: u64, cx: &mut Context<Self>) {
        if crate::browser_engine::features::resume_download(key) {
            self.browser_shared.downloads.iter_mut().filter(|download| download.key == key).for_each(|download| {
                download.paused = false;
                download.interrupted = false;
            });
        } else {
            self.hub.read_notice("This download cannot be continued. Start it again from the page.".to_string());
        }
        cx.notify();
    }

    pub(crate) fn browser_show_download_in_folder(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(download) = self.browser_shared.downloads.iter().find(|download| download.key == key) else { return };
        match reveal_plan(Path::new(&download.path), |path| path.exists()) {
            RevealPlan::SelectFile(file) => select_in_explorer(&file),
            RevealPlan::OpenFolder(folder) => open_folder_in_explorer(&folder),
            RevealPlan::Missing => self.hub.read_notice("File was moved or deleted".to_string()),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn download(finished: Option<bool>, paused: bool, interrupted: bool) -> Download {
        Download { key: 1, url: String::new(), path: String::new(), received: 50, total: 200, finished, paused, interrupted }
    }

    #[::core::prelude::v1::test]
    fn status_follows_the_flags() {
        assert_eq!(download_status(&download(None, false, false)), DownloadStatus::Running);
        assert_eq!(download_status(&download(None, true, false)), DownloadStatus::Paused);
        assert_eq!(download_status(&download(None, false, true)), DownloadStatus::Interrupted);
        assert_eq!(download_status(&download(Some(true), false, false)), DownloadStatus::Done);
        assert_eq!(download_status(&download(Some(false), false, false)), DownloadStatus::Failed);
    }

    #[::core::prelude::v1::test]
    fn labels_show_progress() {
        assert_eq!(download_status_label("a.zip", &download(None, true, false)), "a.zip  ·  paused at 25%");
        assert_eq!(download_status_label("a.zip", &download(None, false, true)), "a.zip  ·  interrupted at 25%");
    }

    #[::core::prelude::v1::test]
    fn reveal_falls_back_to_the_folder_then_to_nothing() {
        let file = Path::new("C:/Downloads/a.zip");
        assert_eq!(reveal_plan(file, |_| true), RevealPlan::SelectFile(file.to_path_buf()));
        assert_eq!(reveal_plan(file, |path| path == Path::new("C:/Downloads")), RevealPlan::OpenFolder(PathBuf::from("C:/Downloads")));
        assert_eq!(reveal_plan(file, |_| false), RevealPlan::Missing);
    }

    #[::core::prelude::v1::test]
    fn explorer_argument_uses_backslashes_and_quotes() {
        assert_eq!(explorer_select_argument(Path::new("C:/Downloads/my file.zip")), "/select,\"C:\\Downloads\\my file.zip\"");
    }
}
