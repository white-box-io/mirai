//! The path row under the file tabs: breadcrumb on the left, server tools and the Saved / Save state on the right.

use std::path::{Path, PathBuf};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{MiraiWindow, NoticeExt as _};
use crate::keymap::{OpenFileFinder, SaveFile};

/// Below this editor width the server chip shows only its icon and dot.
const NARROW_BELOW: f32 = 520.;
const LINK_CACHE_SECONDS: u64 = 3;
static EDITOR_WIDTH: AtomicU32 = AtomicU32::new(0);
static LINK_CACHE: Mutex<Option<(PathBuf, Instant, bool)>> = Mutex::new(None);

const SYNC_REFRESH_SECONDS: u64 = 60;
const MAX_SYNC_ENTRIES: usize = 256;
static SYNC_GENERATION: AtomicU32 = AtomicU32::new(0);
static SYNC_CACHE: LazyLock<Mutex<HashMap<PathBuf, SyncEntry>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn store_sync_entry(cache: &mut HashMap<PathBuf, SyncEntry>, path: PathBuf, entry: SyncEntry) {
    if !cache.contains_key(&path) {
        while cache.len() >= MAX_SYNC_ENTRIES {
            let oldest = cache.iter().min_by_key(|(_, known)| known.checked_at).map(|(known_path, _)| known_path.clone());
            let Some(oldest) = oldest else { break };
            cache.remove(&oldest);
        }
    }
    cache.insert(path, entry);
}

/// Call after an upload or download: every file's server state is checked again.
pub(crate) fn invalidate_server_state() {
    SYNC_GENERATION.fetch_add(1, Ordering::Relaxed);
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SyncState {
    Unknown,
    InSync,
    NotUploaded,
    ServerChanged,
}

impl SyncState {
    fn label(self) -> &'static str {
        match self {
            SyncState::Unknown => "Server",
            SyncState::InSync => "In sync",
            SyncState::NotUploaded => "Not uploaded",
            SyncState::ServerChanged => "Server changed",
        }
    }

    /// None keeps the neutral grey.
    fn color(self, cx: &App) -> Option<Hsla> {
        let theme = cx.theme();
        match self {
            SyncState::Unknown => None,
            SyncState::InSync => Some(theme.success),
            SyncState::NotUploaded => Some(theme.warning),
            SyncState::ServerChanged => Some(theme.danger),
        }
    }
}

struct SyncEntry {
    state: SyncState,
    stamp: Option<(std::time::SystemTime, u64)>,
    generation: u32,
    checked_at: Option<Instant>,
    in_flight: bool,
}

fn local_stamp(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// Background only. Baseline = the server md5 Mirai last saw (pull/upload record) or the last server checkpoint in git.
/// Server changed: server md5 differs from the baseline. Not uploaded: local md5 differs from the baseline
/// (or the server has no such file). In sync: server md5 equals local md5.
fn compute_sync_state(path: &Path) -> SyncState {
    let file = path.to_string_lossy().into_owned();
    let Some(connection) = office::connection_for(&file) else { return SyncState::Unknown };
    let Ok(remote_path) = connection.remote_path(&file) else { return SyncState::Unknown };
    let Some(local) = office::remote::local_md5(path) else { return SyncState::Unknown };
    let baseline = office::seen::last_seen(&connection, &remote_path).or_else(|| office::git_checkpoints::server_baseline(path).map(|bytes| office::transport::md5_hex(&bytes)));
    let Ok(transport) = office::transport::open(&connection) else { return SyncState::Unknown };
    let Ok(mut hashes) = transport.md5(std::slice::from_ref(&remote_path)) else { return SyncState::Unknown };
    let Some(server) = hashes.remove(&remote_path) else { return SyncState::NotUploaded };
    if server == local {
        return SyncState::InSync;
    }
    match baseline {
        Some(baseline) if baseline != server => SyncState::ServerChanged,
        Some(_) => SyncState::NotUploaded,
        None => SyncState::Unknown,
    }
}

/// True when `path` is inside a project linked to a server. Cached briefly because it reads the links file.
pub(crate) fn is_linked_to_server(path: &Path) -> bool {
    let mut cache = LINK_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((cached_path, checked_at, linked)) = cache.as_ref()
        && cached_path == path
        && checked_at.elapsed() < Duration::from_secs(LINK_CACHE_SECONDS)
    {
        return *linked;
    }
    let linked = office::connection_for(&path.to_string_lossy()).is_some();
    *cache = Some((path.to_path_buf(), Instant::now(), linked));
    linked
}

/// An invisible element that records the editor column width, so the row can shrink its chip.
pub(crate) fn editor_width_probe() -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let width = f32::from(bounds.size.width) as u32;
            let old = EDITOR_WIDTH.swap(width, Ordering::Relaxed);
            let was_narrow = (old as f32) < NARROW_BELOW;
            let is_narrow = (width as f32) < NARROW_BELOW;
            if was_narrow != is_narrow || old == 0 {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// Last measured width of the editor column in pixels (0 before the first frame).
pub(crate) fn editor_width() -> f32 {
    EDITOR_WIDTH.load(Ordering::Relaxed) as f32
}

fn editor_is_narrow() -> bool {
    let width = EDITOR_WIDTH.load(Ordering::Relaxed) as f32;
    width > 0. && width < NARROW_BELOW
}

/// The server items of the editor's ⋯ menu.
pub(crate) fn server_menu_items(menu: PopupMenu, view: &WeakEntity<MiraiWindow>, path: &Path) -> PopupMenu {
    let item = |menu: PopupMenu, label: &'static str, action: fn(&mut MiraiWindow, PathBuf, &mut Window, &mut Context<MiraiWindow>)| {
        let view = view.clone();
        let path = path.to_path_buf();
        menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| action(this, path.clone(), window, cx)).ok();
        }))
    };
    let menu = item(menu.separator().label("Server"), "Compare with server", MiraiWindow::diff_with_server);
    let menu = item(menu, "Download from server", MiraiWindow::download_from_server);
    let menu = item(menu, "Upload to server", MiraiWindow::confirm_upload_file);
    let menu = item(menu, "Open server terminal", MiraiWindow::open_server_terminal);
    item(menu, "Copy server path", MiraiWindow::copy_server_path)
}

impl MiraiWindow {
    pub(crate) fn go_to_file_item(view: &WeakEntity<MiraiWindow>) -> PopupMenuItem {
        let view = view.clone();
        PopupMenuItem::new("Go to file…").on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.on_open_file_finder(&OpenFileFinder, window, cx)).ok();
        })
    }

    pub(crate) fn copy_server_path(&mut self, path: PathBuf, _window: &mut Window, cx: &mut Context<Self>) {
        let remote = office::connection_for(&path.to_string_lossy()).and_then(|connection| connection.remote_path(&path.to_string_lossy()).ok());
        match remote {
            Some(remote_path) => {
                cx.write_to_clipboard(ClipboardItem::new_string(remote_path));
                self.hub.read_notice("Server path copied".to_string());
            }
            None => self.hub.read_notice("This folder is not linked to a server".to_string()),
        }
    }

    /// Row 2: breadcrumb, then (when linked) the server group, then Saved / Save.
    pub(crate) fn render_path_row(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pane = self.editor_pane.read(cx);
        let active_path = pane.active_file_path()?.to_path_buf();
        let dirty = pane.files().get(pane.active_index()).is_some_and(|file| file.is_dirty());
        let linked = is_linked_to_server(&active_path);
        let actions = h_flex()
            .gap_1()
            .items_center()
            .when(linked, |row| row.child(self.render_server_group(&active_path, cx)).child(self.render_row_divider(cx)))
            .child(self.render_split_button(cx))
            .children(crate::editor_split_upload::upload_status().map(|status| div().px_1().text_color(cx.theme().muted_foreground).child(status)))
            .child(self.render_save_state(dirty, cx))
            .into_any_element();
        self.editor_pane.update(cx, |pane, cx| pane.render_path_row(actions, cx))
    }

    fn render_split_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_split = self.editor_pane.read(cx).is_split();
        let view = cx.entity();
        Button::new("editor-split")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .icon(ui::mirai_icon("split"))
            .tooltip("Split editor")
            .dropdown_menu(move |menu, _, _| MiraiWindow::split_menu_items(menu, &view, is_split))
    }

    fn render_row_divider(&self, cx: &App) -> impl IntoElement + use<> {
        div().w(px(1.)).h(px(16.)).flex_none().bg(ui::synara::inset_border(cx))
    }

    fn render_save_state(&self, dirty: bool, cx: &mut Context<Self>) -> AnyElement {
        if !dirty {
            return div().px_1().text_color(cx.theme().muted_foreground).child("Saved").into_any_element();
        }
        Button::new("editor-save")
            .ghost()
            .rounded(ui::kit::tokens::button_radius())
            .label("Save")
            .tooltip("Save the file")
            .on_click(cx.listener(|this, _, window, cx| this.on_save_file(&SaveFile, window, cx)))
            .into_any_element()
    }

    fn render_server_group(&mut self, path: &Path, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = self.server_sync_state(path, cx);
        let state_color = state.color(cx);
        let highlight = |wanted: SyncState| if state == wanted { state_color } else { None };
        h_flex()
            .gap_1()
            .items_center()
            .child(self.render_server_chip(state, path, cx))
            .child(self.render_server_button("server-compare", "diff", "Compare with server", path, None, MiraiWindow::diff_with_server, cx))
            .child(self.render_server_button("server-download", "download", "Download from server", path, highlight(SyncState::ServerChanged), MiraiWindow::download_from_server, cx))
            .child(self.render_server_button("server-upload", "upload", "Upload to server", path, highlight(SyncState::NotUploaded), MiraiWindow::confirm_upload_file, cx))
    }

    /// The cached state for `path` now; starts a background check when the cache is missing or stale.
    fn server_sync_state(&mut self, path: &Path, cx: &mut Context<Self>) -> SyncState {
        let stamp = local_stamp(path);
        let generation = SYNC_GENERATION.load(Ordering::Relaxed);
        let (state, needs_check) = {
            let mut cache = SYNC_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if !cache.contains_key(path) && cache.len() >= MAX_SYNC_ENTRIES {
                let oldest = cache.iter().min_by_key(|(_, known)| known.checked_at).map(|(known_path, _)| known_path.clone());
                if let Some(oldest) = oldest {
                    cache.remove(&oldest);
                }
            }
            let entry = cache.entry(path.to_path_buf()).or_insert_with(|| SyncEntry { state: SyncState::Unknown, stamp: None, generation, checked_at: None, in_flight: false });
            let stale = entry.stamp != stamp || entry.generation != generation || entry.checked_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(SYNC_REFRESH_SECONDS));
            let needs_check = stale && !entry.in_flight;
            if needs_check {
                entry.in_flight = true;
            }
            (entry.state, needs_check)
        };
        if needs_check {
            let checked_path = path.to_path_buf();
            let work = cx.background_executor().spawn({
                let checked_path = checked_path.clone();
                async move { compute_sync_state(&checked_path) }
            });
            cx.spawn(async move |this, cx| {
                let result = work.await;
                if let Ok(mut cache) = SYNC_CACHE.lock() {
                    store_sync_entry(&mut cache, checked_path, SyncEntry { state: result, stamp, generation, checked_at: Some(Instant::now()), in_flight: false });
                }
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        if crate::live_server::live_note(path) == Some(crate::live_server::LiveNote::LiveIsNewer) {
            return SyncState::ServerChanged;
        }
        state
    }

    fn render_server_chip(&self, state: SyncState, path: &Path, cx: &App) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let dot_color = state.color(cx).unwrap_or(muted);
        let tooltip = match crate::live_server::live_note(path) {
            Some(crate::live_server::LiveNote::Pulled) => Some("Pulled from server"),
            Some(crate::live_server::LiveNote::LiveIsNewer) => Some("Live copy is newer than your file"),
            None => None,
        };
        h_flex()
            .id("server-chip")
            .when_some(tooltip, |chip, text| chip.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(text).build(window, cx)))
            .h(px(24.))
            .px_1p5()
            .gap_1p5()
            .items_center()
            .flex_none()
            .text_color(muted)
            .child(div().size(px(6.)).rounded_full().bg(dot_color))
            .when(!editor_is_narrow(), |chip| chip.child(state.label()))
    }

    fn render_server_button(
        &self,
        id: &'static str,
        icon: &'static str,
        tooltip: &'static str,
        path: &Path,
        highlight: Option<Hsla>,
        action: fn(&mut MiraiWindow, PathBuf, &mut Window, &mut Context<MiraiWindow>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let path = path.to_path_buf();
        let icon_element = match highlight {
            Some(color) => ui::mirai_icon(icon).text_color(color),
            None => ui::mirai_icon(icon),
        };
        div()
            .rounded(ui::kit::tokens::button_radius())
            .when_some(highlight, |wrapper, color| wrapper.bg(color.opacity(0.12)))
            .child(
                Button::new(id)
                    .ghost()
                    .with_size(ui::ICON_BUTTON)
                    .icon(icon_element)
                    .tooltip(tooltip)
                    .on_click(cx.listener(move |this, _, window, cx| action(this, path.clone(), window, cx))),
            )
    }
}
