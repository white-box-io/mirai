//! Shared bounded LRU cache for decoded media previews, keyed by path + mtime + file size.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use gpui_kit::RenderImage;

/// Maximum decoded image bytes retained in memory across closed/background tabs (64 MB).
const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileStamp {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub size: u64,
}

impl FileStamp {
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        Ok(Self { path: path.to_path_buf(), modified: meta.modified().ok(), size: meta.len() })
    }
}

#[derive(Clone)]
pub enum CachedAsset {
    Image {
        render: Option<Arc<RenderImage>>,
        dimensions: Option<(u32, u32)>,
        format_name: &'static str,
        downscaled: bool,
        bytes: usize,
    },
    AudioSummary {
        duration_secs: f64,
        sample_rate: u32,
        channels: u16,
        peaks: Arc<Vec<f32>>,
    },
}

impl CachedAsset {
    fn byte_cost(&self) -> usize {
        match self {
            Self::Image { bytes, .. } => *bytes,
            Self::AudioSummary { peaks, .. } => peaks.len() * std::mem::size_of::<f32>(),
        }
    }
}

struct Entry {
    asset: CachedAsset,
    last_used: u64,
    cost: usize,
}

struct CacheState {
    entries: HashMap<FileStamp, Entry>,
    total_bytes: usize,
    tick: u64,
}

static CACHE: OnceLock<Mutex<CacheState>> = OnceLock::new();

fn state() -> &'static Mutex<CacheState> {
    CACHE.get_or_init(|| Mutex::new(CacheState { entries: HashMap::new(), total_bytes: 0, tick: 0 }))
}

pub fn get(stamp: &FileStamp) -> Option<CachedAsset> {
    let mut guard = state().lock().ok()?;
    guard.tick += 1;
    let tick = guard.tick;
    let entry = guard.entries.get_mut(stamp)?;
    entry.last_used = tick;
    Some(entry.asset.clone())
}

pub fn insert(stamp: FileStamp, asset: CachedAsset) {
    let Ok(mut guard) = state().lock() else { return };
    // Remove stale versions of the same path first so old mtimes never linger.
    remove_path_locked(&mut guard, &stamp.path);
    let cost = asset.byte_cost();
    if cost > MAX_CACHE_BYTES {
        return;
    }
    guard.tick += 1;
    let tick = guard.tick;
    guard.total_bytes += cost;
    guard.entries.insert(stamp, Entry { asset, last_used: tick, cost });
    evict_locked(&mut guard);
}

pub fn invalidate_path(path: &Path) {
    if let Ok(mut guard) = state().lock() {
        remove_path_locked(&mut guard, path);
    }
}

fn remove_path_locked(guard: &mut CacheState, path: &Path) {
    let stale: Vec<FileStamp> = guard.entries.keys().filter(|key| key.path == path).cloned().collect();
    for key in stale {
        if let Some(removed) = guard.entries.remove(&key) {
            guard.total_bytes = guard.total_bytes.saturating_sub(removed.cost);
        }
    }
}

fn evict_locked(guard: &mut CacheState) {
    while guard.total_bytes > MAX_CACHE_BYTES {
        let Some(oldest) = guard.entries.iter().min_by_key(|(_, entry)| entry.last_used).map(|(key, _)| key.clone()) else {
            break;
        };
        if let Some(removed) = guard.entries.remove(&oldest) {
            guard.total_bytes = guard.total_bytes.saturating_sub(removed.cost);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn invalidates_previous_stamp_for_same_path() {
        let path = PathBuf::from("test-cache-stamp.png");
        let first = FileStamp { path: path.clone(), modified: None, size: 10 };
        let second = FileStamp { path: path.clone(), modified: None, size: 20 };
        insert(first.clone(), CachedAsset::Image { render: None, dimensions: Some((10, 10)), format_name: "PNG", downscaled: false, bytes: 100 });
        insert(second.clone(), CachedAsset::Image { render: None, dimensions: Some((20, 20)), format_name: "PNG", downscaled: false, bytes: 200 });
        assert!(get(&first).is_none());
        assert!(get(&second).is_some());
        invalidate_path(&path);
        assert!(get(&second).is_none());
    }
}
