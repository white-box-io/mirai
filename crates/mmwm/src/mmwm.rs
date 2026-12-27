//! Mirai multi work mode (mmwm): a second window in the same Mirai process for running agents on many
//! projects at once. No editor, no terminal: only threads, chat, details and review. It shares the hub,
//! threads, workers, quotas and settings with the main window, so changes show live in both.
//!
//! The main window opens it (`open_mmwm_window`) and registers how "Open IDE" brings itself up (`set_open_ide`).

mod composer;
pub mod data;
mod history;
mod home;
mod inbox;
mod kit;
mod look;
mod pull_request;
mod quick_switch;
mod review;
mod right_panel;
mod sidebar;
mod thread;
mod window;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use hub::HubHandle;

pub use window::MmwmWindow;
pub use window::actions::bind_keys;

/// Shows the main window on a project (folder) and a thread, opening it again when it was closed.
pub type OpenIde = std::rc::Rc<dyn Fn(Option<String>, Option<String>, &mut App)>;

struct OpenIdeHook(OpenIde);

impl Global for OpenIdeHook {}

struct OpenSettingsHook(std::rc::Rc<dyn Fn(&mut App)>);

impl Global for OpenSettingsHook {}

/// The main window calls this once at start: the sidebar's Settings row opens Settings there.
pub fn set_open_settings(open_settings: std::rc::Rc<dyn Fn(&mut App)>, cx: &mut App) {
    cx.set_global(OpenSettingsHook(open_settings));
}

pub(crate) fn open_settings(cx: &mut App) {
    if let Some(OpenSettingsHook(open_settings)) = cx.try_global::<OpenSettingsHook>() {
        let open_settings = open_settings.clone();
        open_settings(cx);
    }
}

/// Draws the main window's model picker chip for a thread (logo, model, effort; opens its three-column picker).
/// The flag drops the thinking level when the row is narrow.
pub type ModelChip = std::rc::Rc<dyn Fn(String, bool, &App) -> AnyElement>;

struct ModelChipHook(ModelChip);

impl Global for ModelChipHook {}

/// The main window calls this once at start, so both windows pick models the same way.
pub fn set_model_chip(model_chip: ModelChip, cx: &mut App) {
    cx.set_global(ModelChipHook(model_chip));
}

pub(crate) fn model_chip(thread_id: &str, compact: bool, cx: &App) -> Option<AnyElement> {
    cx.try_global::<ModelChipHook>().map(|ModelChipHook(model_chip)| model_chip(thread_id.to_string(), compact, cx))
}

/// Called with the new pick when the draft's account, model or thinking changes in the picker.
pub type OnDraftPick = std::rc::Rc<dyn Fn(data::draft_choice::DraftChoice, &mut App)>;

/// Draws the same chip and picker for a thread that does not exist yet (Home).
pub type DraftModelChip = std::rc::Rc<dyn Fn(data::draft_choice::DraftChoice, OnDraftPick, bool, &App) -> AnyElement>;

struct DraftModelChipHook(DraftModelChip);

impl Global for DraftModelChipHook {}

/// The main window calls this once at start, so Home picks the account and model like an open thread.
pub fn set_draft_model_chip(model_chip: DraftModelChip, cx: &mut App) {
    cx.set_global(DraftModelChipHook(model_chip));
}

pub(crate) fn draft_model_chip(choice: data::draft_choice::DraftChoice, on_pick: OnDraftPick, compact: bool, cx: &App) -> Option<AnyElement> {
    cx.try_global::<DraftModelChipHook>().map(|DraftModelChipHook(model_chip)| model_chip(choice, on_pick, compact, cx))
}

struct MmwmWindowHandle(AnyWindowHandle);

impl Global for MmwmWindowHandle {}

/// The main window calls this once at start, so "Open IDE" can reach it.
pub fn set_open_ide(open_ide: OpenIde, cx: &mut App) {
    cx.set_global(OpenIdeHook(open_ide));
}

pub(crate) fn open_ide(folder: Option<String>, thread_id: Option<String>, cx: &mut App) {
    if let Some(OpenIdeHook(open_ide)) = cx.try_global::<OpenIdeHook>() {
        let open_ide = open_ide.clone();
        open_ide(folder, thread_id, cx);
    }
}

/// True while the mmwm window is open.
pub fn is_open(cx: &mut App) -> bool {
    match cx.try_global::<MmwmWindowHandle>() {
        Some(MmwmWindowHandle(handle)) => handle.update(cx, |_, _, _| ()).is_ok(),
        None => false,
    }
}

/// Opens the multi work mode window, or brings it to the front when it is already open.
pub fn open_mmwm_window(hub: HubHandle, cx: &mut App) {
    if let Some(MmwmWindowHandle(handle)) = cx.try_global::<MmwmWindowHandle>()
        && handle.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(1440.), px(900.)), cx)),
        window_min_size: Some(size(px(900.), px(560.))),
        app_id: Some("mirai-mmwm".into()),
        ..TitleBar::window_options()
    };
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        window.set_window_title("Mirai · multi work mode");
        let view = cx.new(|cx| MmwmWindow::new(hub, window, cx));
        view.update(cx, |this, cx| this.focus_composer(window, cx));
        view
    });
    match opened {
        Ok((handle, _)) => cx.set_global(MmwmWindowHandle(handle)),
        Err(error) => eprintln!("Mirai could not open the multi work mode window: {error:#}"),
    }
}
