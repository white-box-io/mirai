//! Opening a server-linked file: pull and back up the live copy once per session, off the UI thread.
//! A file with your own edits is never overwritten; a banner asks instead.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use office::live_guard::OpenAction;

use crate::MiraiWindow;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum LiveNote {
    Pulled,
    LiveIsNewer,
}

static OPENED_THIS_SESSION: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
static NOTES: LazyLock<Mutex<HashMap<PathBuf, LiveNote>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn live_note(path: &Path) -> Option<LiveNote> {
    NOTES.lock().ok().and_then(|notes| notes.get(path).copied())
}

fn set_note(path: &Path, note: LiveNote) {
    if let Ok(mut notes) = NOTES.lock() {
        notes.insert(path.to_path_buf(), note);
    }
}

/// A download or upload made local and live match, so the "Live copy is newer" bar goes.
pub(crate) fn forget_live_note(path: &Path) {
    clear_note(path);
}

fn clear_note(path: &Path) {
    if let Ok(mut notes) = NOTES.lock() {
        notes.remove(path);
    }
}

fn first_open_this_session(path: &Path) -> bool {
    OPENED_THIS_SESSION.lock().map(|mut opened| opened.insert(path.to_path_buf())).unwrap_or(false)
}

/// The project's own choice wins; without one, the global setting decides.
fn pull_on_open_enabled(path: &Path) -> bool {
    let project_choice = office::connection::link_holding(&path.to_string_lossy()).and_then(|link| link.pull_on_open);
    project_choice.unwrap_or_else(|| !agent::store::load_preferences().pull_on_open_off)
}

impl MiraiWindow {
    pub(crate) fn pull_on_open(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if !pull_on_open_enabled(path) || !path.is_file() || !crate::editor_header::is_linked_to_server(path) || !first_open_this_session(path) {
            return;
        }
        let file = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&file) else { return };
        let buffer_dirty = self.editor_pane.read(cx).is_path_dirty(path);
        let opened = path.to_path_buf();
        let work = cx.background_executor().spawn(async move { office::live_guard::pull_on_open(&connection, &file, buffer_dirty) });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            let _ = this.update_in(cx, |this, window, cx| this.finish_pull_on_open(&opened, outcome, window, cx));
        })
        .detach();
    }

    fn finish_pull_on_open(&mut self, path: &Path, outcome: anyhow::Result<OpenAction>, window: &mut Window, cx: &mut Context<Self>) {
        match outcome {
            Ok(OpenAction::PullSilently) if !self.editor_pane.read(cx).is_path_dirty(path) => {
                set_note(path, LiveNote::Pulled);
                self.editor_pane.update(cx, |pane, cx| pane.reload_path(path, window, cx));
            }
            Ok(OpenAction::PullSilently | OpenAction::LiveIsNewer) => set_note(path, LiveNote::LiveIsNewer),
            Ok(OpenAction::InSync | OpenAction::NotOnServer | OpenAction::Ignored) | Err(_) => return,
        }
        crate::editor_header::invalidate_server_state();
        cx.notify();
    }

    /// "Live copy is newer" bar under the path row of the active file.
    pub(crate) fn render_live_banner(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let path = self.editor_pane.read(cx).active_file_path()?.to_path_buf();
        if live_note(&path) != Some(LiveNote::LiveIsNewer) {
            return None;
        }
        let theme = cx.theme().clone();
        let (compare_path, use_path, keep_path) = (path.clone(), path.clone(), path);
        let banner = h_flex()
            .w_full()
            .flex_none()
            .px_3()
            .py_1()
            .gap_2()
            .items_center()
            .bg(theme.warning.opacity(0.12))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).child("Live copy is newer"))
            .child(Button::new("live-compare").ghost().label("Compare").on_click(cx.listener(move |this, _, window, cx| this.diff_with_server(compare_path.clone(), window, cx))))
            .child(Button::new("live-use").ghost().label("Use live").on_click(cx.listener(move |this, _, window, cx| this.use_live_copy(use_path.clone(), window, cx))))
            .child(Button::new("live-keep").ghost().label("Keep mine").on_click(cx.listener(move |_, _, _, cx| {
                clear_note(&keep_path);
                cx.notify();
            })));
        Some(banner.into_any_element())
    }

    fn use_live_copy(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_unsaved(&path, cx) {
            return;
        }
        clear_note(&path);
        self.download_from_server(path, window, cx);
    }
}
