//! Auto-save: Off, After delay (1 s after the last edit) or On focus change (tab switch or window loses focus).

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::settings_kit::CONTROL_HEIGHT;

const OFF: u8 = 0;
const AFTER_DELAY: u8 = 1;
const ON_FOCUS_CHANGE: u8 = 2;
const CHECK_EVERY: Duration = Duration::from_millis(500);
const IDLE_BEFORE_SAVE: Duration = Duration::from_secs(1);

static MODE: AtomicU8 = AtomicU8::new(OFF);
static LOOP_STARTED: AtomicBool = AtomicBool::new(false);

const MODES: [(u8, &str, &str); 3] = [(OFF, "off", "Off"), (AFTER_DELAY, "delay", "After delay"), (ON_FOCUS_CHANGE, "focus", "On focus change")];

fn mode_from_name(name: &str) -> u8 {
    MODES.iter().find(|(_, stored, _)| *stored == name).map_or(OFF, |(mode, _, _)| *mode)
}

fn mode_label(mode: u8) -> &'static str {
    MODES.iter().find(|(known, _, _)| *known == mode).map_or("Off", |(_, _, label)| label)
}

impl MiraiWindow {
    /// Starts the one background check that saves files; safe to call again.
    pub(crate) fn start_auto_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if LOOP_STARTED.swap(true, Ordering::Relaxed) {
            return;
        }
        MODE.store(mode_from_name(&agent::store::load_preferences().editor_auto_save), Ordering::Relaxed);
        cx.spawn_in(window, async move |this, cx| {
            let mut was_active = true;
            loop {
                cx.background_executor().timer(CHECK_EVERY).await;
                let finished = this.update_in(cx, |this, window, cx| {
                    let is_active = window.is_window_active();
                    let left_window = was_active && !is_active;
                    was_active = is_active;
                    this.auto_save_tick(left_window, window, cx);
                });
                if finished.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn auto_save_tick(&mut self, left_window: bool, window: &mut Window, cx: &mut Context<Self>) {
        let indexes = match MODE.load(Ordering::Relaxed) {
            AFTER_DELAY => self.editor_pane.read(cx).dirty_idle_indexes(IDLE_BEFORE_SAVE),
            ON_FOCUS_CHANGE if left_window => self.editor_pane.read(cx).dirty_indexes(),
            _ => Vec::new(),
        };
        self.auto_save_indexes(indexes, window, cx);
    }

    /// Called before another tab is shown.
    pub(crate) fn auto_save_on_tab_leave(&mut self, previous: usize, window: &mut Window, cx: &mut Context<Self>) {
        if MODE.load(Ordering::Relaxed) != ON_FOCUS_CHANGE || !self.editor_pane.read(cx).dirty_indexes().contains(&previous) {
            return;
        }
        self.auto_save_indexes(vec![previous], window, cx);
    }

    fn auto_save_indexes(&mut self, indexes: Vec<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if indexes.is_empty() {
            return;
        }
        for index in indexes {
            if let Ok(Some(saved)) = self.editor_pane.update(cx, |pane, cx| pane.save_index(index, window, cx)) {
                self.record_local_history(saved, cx);
            }
        }
        self.refresh_git_branch();
        cx.notify();
    }

    fn set_auto_save_mode(&mut self, mode: u8, cx: &mut Context<Self>) {
        MODE.store(mode, Ordering::Relaxed);
        let stored = MODES.iter().find(|(known, _, _)| *known == mode).map_or("off", |(_, stored, _)| stored);
        let mut preferences = agent::store::load_preferences();
        preferences.editor_auto_save = stored.to_string();
        agent::store::save_preferences(&preferences);
        cx.notify();
    }

    /// The Settings row (Editor page, Behaviour).
    pub(crate) fn auto_save_setting_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let current = mode_from_name(&agent::store::load_preferences().editor_auto_save);
        let view = cx.entity();
        let picker = Button::new("auto-save-mode").outline().h(CONTROL_HEIGHT).label(mode_label(current)).dropdown_caret(true).dropdown_menu(move |mut menu, _, _| {
            for (mode, _, label) in MODES {
                let view = view.clone();
                menu = menu.item(PopupMenuItem::new(label).checked(mode == current).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_auto_save_mode(mode, cx))));
            }
            menu
        });
        crate::settings_modal::keyed_row("files.autoSave", "Auto save", "Saves open files by itself: after 1 s without typing, or when focus leaves the file or window.", picker, cx)
    }
}
