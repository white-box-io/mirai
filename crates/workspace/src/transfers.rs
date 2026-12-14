//! Downloads and uploads from/to the server, with progress you can see: the status bar shows the running (or last) one, and a
//! click opens the Transfers sheet with every file's result. Work runs on its own thread; each finished file
//! is sent back as soon as it is done.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::remote::PullResult;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::{MiraiWindow, NoticeExt as _};

const SHEET_WIDTH: Pixels = px(520.);
/// Files listed per transfer; the counts stay exact past it.
const MAX_LINES: usize = 500;
/// Transfers kept in the sheet.
const MAX_TRANSFERS: usize = 20;
/// Characters of a remote path shown before the middle is cut.
const PATH_CHARS: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TransferKind {
    Download,
    Upload,
}

#[derive(Clone, PartialEq, Debug)]
enum ItemState {
    Queued,
    Active,
    Done,
    Failed(String),
    Blocked,
    Skipped,
}

struct FileItem {
    path: PathBuf,
    name: String,
    relative: String,
    size: Option<u64>,
    state: ItemState,
    finished_at: Option<Instant>,
}

impl FileItem {
    fn new(path: PathBuf, relative: String, state: ItemState) -> Self {
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| relative.clone());
        let size = std::fs::metadata(&path).ok().map(|meta| meta.len());
        Self { path, name, relative, size, state, finished_at: None }
    }

    fn set_state(&mut self, state: ItemState) {
        if matches!(state, ItemState::Done | ItemState::Failed(_) | ItemState::Blocked | ItemState::Skipped) {
            self.finished_at = Some(Instant::now());
        }
        self.state = state;
    }

    fn is_active(&self) -> bool {
        matches!(self.state, ItemState::Queued | ItemState::Active)
    }
}

pub(crate) struct Transfer {
    id: u64,
    kind: TransferKind,
    title: String,
    /// "project · user@host"; empty when unknown.
    server: String,
    /// 0 while the server folder is still being listed.
    total: usize,
    downloaded: usize,
    unchanged: usize,
    failed: usize,
    current: String,
    finished: bool,
    error: Option<String>,
    /// Set by Cancel; the download thread stops after the file it is on.
    cancel: Arc<AtomicBool>,
    items: Vec<FileItem>,
    hidden_lines: usize,
}

mod model;
pub(crate) use model::*;
mod helpers;
use helpers::*;
mod downloads;
mod sheet;
use sheet::*;
