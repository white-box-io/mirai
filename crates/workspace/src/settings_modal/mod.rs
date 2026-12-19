//! Settings as a centered modal over the app: frame, nav, search, rows with "changed" and reset, controls,
//! the runtime that applies settings, and the settings.json sync. The pages themselves live in `settings_view`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::settings_view::{NAV, NavEntry, SettingsTab};
use crate::MiraiWindow;

mod autofetch;
mod change;
mod controls;
pub(crate) use controls::dropdown_control;
mod frame;
mod json_sync;
mod nav;
mod pages;
mod preferences;
mod rows;
mod rows_appearance;
mod rows_editor;
mod rows_team;
mod rows_terminal_git;
mod runtime;
mod search;
pub(crate) mod text_fields;

pub(crate) use rows::keyed_row;

/// What the window keeps about the open modal.
pub(crate) struct SettingsModal {
    /// The page shown; None = the modal is closed.
    pub(crate) open: Option<SettingsTab>,
    focus: FocusHandle,
    focus_pending: bool,
    runtime: runtime::AppliedSettings,
    last_fetch: Option<std::time::Instant>,
}

impl SettingsModal {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self { open: None, focus: cx.focus_handle(), focus_pending: false, runtime: Default::default(), last_fetch: None }
    }
}

impl MiraiWindow {
    pub fn open_settings(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.settings_modal.open.is_none() {
            self.settings_modal.focus_pending = true;
        }
        self.settings_modal.open = Some(tab);
        if tab == SettingsTab::ApiKeys {
            self.api_keys.reload();
        }
        cx.notify();
    }

    pub(crate) fn close_settings_modal(&mut self, cx: &mut Context<Self>) {
        if self.settings_modal.open.take().is_some() {
            self.composer_focus_wanted.set(true);
            cx.notify();
        }
    }

    pub(crate) fn settings_modal_open(&self) -> bool {
        self.settings_modal.open.is_some()
    }

    pub(crate) fn toggle_settings_modal(&mut self, cx: &mut Context<Self>) {
        if self.settings_modal_open() {
            self.close_settings_modal(cx);
        } else {
            self.open_settings(SettingsTab::Look, cx);
        }
    }
}
