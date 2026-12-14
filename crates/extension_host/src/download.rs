//! `download-file`: fetch a URL into the extension's work folder and unpack it.

use crate::http::{download_to_file, hide_window};
use anyhow::{Context, Result, bail};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadKind {
    Gzip,
    GzipTar,
    Zip,
    Uncompressed,
}

/// A path the extension gave, inside its work folder. Absolute paths and `..` are refused.
pub fn resolve_in_work_dir(work_dir: &Path, relative: &str) -> Result<PathBuf> {
    let candidate = Path::new(relative);
    let escapes = candidate.components().any(|part| matches!(part, Component::ParentDir | Component::RootDir | Component::Prefix(_)));
    if escapes {
        bail!("path {relative:?} is outside the extension folder");
    }
    Ok(work_dir.join(candidate))
}

pub fn download_file(work_dir: &Path, url: &str, relative_path: &str, kind: DownloadKind) -> Result<()> {
    anyhow::ensure!(url.starts_with("https://") || url.starts_with("http://"), "only http(s) downloads are allowed");
    let target = resolve_in_work_dir(work_dir, relative_path)?;
    match kind {
        DownloadKind::Uncompressed => download_plain(url, &target),
        DownloadKind::Gzip => download_gzip(url, &target),
        DownloadKind::GzipTar | DownloadKind::Zip => download_and_unpack(url, work_dir, &target),
    }
}

fn download_plain(url: &str, target: &Path) -> Result<()> {
    create_parent(target)?;
    download_to_file(url, target)
}

fn download_gzip(url: &str, target: &Path) -> Result<()> {
    let archive = temporary_archive(target);
    create_parent(&archive)?;
    download_to_file(url, &archive)?;
    let unpacked = unpack_gzip_file(&archive, target);
    std::fs::remove_file(&archive).ok();
    unpacked
}

fn unpack_gzip_file(archive: &Path, target: &Path) -> Result<()> {
    let file = std::fs::File::open(archive).context("could not open the download")?;
    let mut content = Vec::new();
    flate2::read::GzDecoder::new(file).read_to_end(&mut content).context("not a valid gzip file")?;
    create_parent(target)?;
    std::fs::write(target, content).context("could not write the unpacked file")
}

fn download_and_unpack(url: &str, work_dir: &Path, target_dir: &Path) -> Result<()> {
    let archive = temporary_archive(target_dir);
    create_parent(&archive)?;
    download_to_file(url, &archive)?;
    std::fs::create_dir_all(target_dir).context("could not create the target folder")?;
    let unpacked = run_tar(&archive, target_dir);
    std::fs::remove_file(&archive).ok();
    debug_assert!(target_dir.starts_with(work_dir));
    unpacked
}

/// Windows 10 ships bsdtar as tar.exe; it reads both .zip and .tar.gz.
fn run_tar(archive: &Path, target_dir: &Path) -> Result<()> {
    let mut command = Command::new(tar_program());
    command.arg("-xf").arg(archive).arg("-C").arg(target_dir);
    hide_window(&mut command);
    let output = command.output().context("could not start tar")?;
    if !output.status.success() {
        bail!("could not unpack the download: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}

fn tar_program() -> PathBuf {
    let system_tar = std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32").join("tar.exe"));
    system_tar.filter(|path| path.exists()).unwrap_or_else(|| PathBuf::from("tar"))
}

fn temporary_archive(target: &Path) -> PathBuf {
    let mut name = target.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".download");
    target.with_file_name(name)
}

fn create_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).context("could not create a folder")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn paths_stay_inside_the_work_folder() {
        let work = Path::new("C:/work");
        assert!(resolve_in_work_dir(work, "zls-0.14/zls.exe").is_ok());
        assert!(resolve_in_work_dir(work, "../evil").is_err());
        assert!(resolve_in_work_dir(work, "C:/evil").is_err());
        assert!(resolve_in_work_dir(work, "/evil").is_err());
    }
}
