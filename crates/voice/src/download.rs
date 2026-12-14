//! Downloads with curl.exe on a background thread. Progress is the size of the `.part` file on disk, so
//! there is nothing to poll except the file system.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, bail};

use crate::catalog::{Item, Kind, find};
use crate::process::command;

#[derive(Clone, PartialEq, Debug)]
pub enum DownloadState {
    Idle,
    Running,
    Failed(String),
}

fn states() -> &'static Mutex<HashMap<String, DownloadState>> {
    static STATES: OnceLock<Mutex<HashMap<String, DownloadState>>> = OnceLock::new();
    STATES.get_or_init(Default::default)
}

fn set_state(id: &str, state: DownloadState) {
    if let Ok(mut map) = states().lock() {
        map.insert(id.to_string(), state);
    }
}

pub fn download_state(id: &str) -> DownloadState {
    states().lock().ok().and_then(|map| map.get(id).cloned()).unwrap_or(DownloadState::Idle)
}

/// Bytes of the item on disk so far (finished files plus the part being written).
pub fn bytes_done(item: &Item) -> u64 {
    let size = |name: &str, extra: &str| std::fs::metadata(item.folder().join(format!("{name}{extra}"))).map_or(0, |meta| meta.len());
    item.files.iter().map(|(_, name)| size(name, "") + size(name, ".part")).sum()
}

/// Starts the download unless it already runs. Returns at once.
pub fn start_download(id: &str) {
    let Some(item) = find(id) else { return };
    if download_state(id) == DownloadState::Running {
        return;
    }
    set_state(id, DownloadState::Running);
    std::thread::spawn(move || {
        let outcome = download_item(item);
        set_state(item.id, outcome.map_or_else(|error| DownloadState::Failed(format!("{error:#}")), |_| DownloadState::Idle));
    });
}

fn download_item(item: &Item) -> Result<()> {
    let folder = item.folder();
    std::fs::create_dir_all(&folder)?;
    for (url, name) in item.files {
        let target = folder.join(name);
        if target.exists() {
            continue;
        }
        let part = folder.join(format!("{name}.part"));
        let output = command("curl.exe").args(["-L", "--fail", "--silent", "--show-error", "-o"]).arg(&part).arg(url).output().context("curl.exe did not run")?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&part);
            bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
        }
        std::fs::rename(&part, &target)?;
    }
    if item.kind == Kind::Engine {
        unpack(item)?;
    }
    Ok(())
}

/// Unzips with Windows' own tar, then marks the item installed.
fn unpack(item: &Item) -> Result<()> {
    let folder = item.folder();
    let (_, zip_name) = item.files[0];
    let status = command("tar").arg("-xf").arg(folder.join(zip_name)).arg("-C").arg(&folder).status().context("tar did not run")?;
    if !status.success() {
        bail!("could not unpack {zip_name}");
    }
    let _ = std::fs::remove_file(folder.join(zip_name));
    std::fs::write(folder.join("installed"), "ok")?;
    Ok(())
}
