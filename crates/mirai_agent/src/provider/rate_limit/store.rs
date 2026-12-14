use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::window::{Decision, decide, recent_only};

pub fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Under an exclusive file lock: records this request when there is room, else says how long to wait.
pub fn try_take_slot(state_file: &Path, allowed: usize, window: Duration) -> std::io::Result<Decision> {
    if let Some(folder) = state_file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(state_file)?;
    file.lock()?;
    let outcome = take_slot_locked(&mut file, allowed, window);
    let _ = file.unlock();
    outcome
}

fn take_slot_locked(file: &mut File, allowed: usize, window: Duration) -> std::io::Result<Decision> {
    let now = now_millis();
    let mut stamps = recent_only(&read_stamps(file)?, now, window);
    let decision = decide(&stamps, now, allowed, window);
    if decision == Decision::Go {
        stamps.push(now);
    }
    write_stamps(file, &stamps)?;
    Ok(decision)
}

fn read_stamps(file: &mut File) -> std::io::Result<Vec<u64>> {
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

fn write_stamps(file: &mut File, stamps: &[u64]) -> std::io::Result<()> {
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(serde_json::to_string(stamps)?.as_bytes())
}
