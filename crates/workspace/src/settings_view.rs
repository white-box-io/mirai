//! Settings, one page per area: General, AI, Projects, Integrations and Mirai app groups in a left nav.
//! The modal that shows them (frame, nav, search, rows) is in `settings_modal`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use agent::store::WorkingAnimation;
use hub::{HubCall, ProjectCall};
use serde_json::Value;
use ui::kit::settings::{settings_card, settings_empty_state, settings_page_header, settings_row, settings_section};
use ui::kit::tokens::text_ui;

use crate::{MiraiWindow, muted_row};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    /// Appearance (the name stays for the callers that open settings).
    Look,
    Editor,
    Notifications,
    Voice,
    Keyboard,
    Accounts,
    ApiKeys,
    Models,
    RulesPrompts,
    Projects,
    Workspaces,
    Servers,
    Databases,
    McpServers,
    LanguageServers,
    ImportExport,
    Advanced,
    Logs,
    Updates,
}

/// Names the pages had before the nav was regrouped.
#[allow(non_upper_case_globals)]
impl SettingsTab {
    pub const Connectors: SettingsTab = SettingsTab::Servers;
    pub const Mysql: SettingsTab = SettingsTab::Databases;
}

/// One nav row: the page, its label and its icon.
pub(crate) type NavEntry = (SettingsTab, &'static str, &'static str);

pub(crate) const NAV: [(&str, &[NavEntry]); 5] = [
    (
        "General",
        &[
            (SettingsTab::Look, "Appearance", "sun"),
            (SettingsTab::Editor, "Editor", "editor"),
            (SettingsTab::Notifications, "Notifications & sounds", "bell"),
            (SettingsTab::Voice, "Voice", "mic"),
            (SettingsTab::Keyboard, "Keyboard shortcuts", "keyboard"),
        ],
    ),
    (
        "AI",
        &[
            (SettingsTab::Accounts, "Accounts", "users"),
            (SettingsTab::ApiKeys, "API keys", "key"),
            (SettingsTab::Models, "Models & defaults", "bot"),
            (SettingsTab::RulesPrompts, "Rules & prompts", "rules"),
        ],
    ),
    ("Projects", &[(SettingsTab::Projects, "Projects", "folder"), (SettingsTab::Workspaces, "Workspaces", "layout")]),
    (
        "Integrations",
        &[
            (SettingsTab::Servers, "Servers", "server"),
            (SettingsTab::Databases, "Databases", "database"),
            (SettingsTab::McpServers, "MCP servers", "plug"),
            (SettingsTab::LanguageServers, "Language servers", "code"),
        ],
    ),
    (
        // The app itself: its data, its version, what it wrote down, and per-computer paths.
        "Mirai app",
        &[(SettingsTab::Updates, "Updates", "refresh"), (SettingsTab::ImportExport, "Import & export", "download"), (SettingsTab::Logs, "Logs", "file-text"), (SettingsTab::Advanced, "This computer", "settings")],
    ),
];

/// Text fields the settings page keeps between draws.
pub(crate) struct SettingsInputs {
    pub(crate) search: Entity<InputState>,
    pub(crate) keyboard_search: Entity<InputState>,
    pub(crate) kaggle_paste: Entity<InputState>,
    pub(crate) account_search: Entity<InputState>,
    new_workspace: Entity<InputState>,
    mcp_port: Entity<InputState>,
    local_mysql: Entity<InputState>,
    pub(crate) backdrop_blur: Entity<SliderState>,
    pub(crate) repo_map_budget: Entity<SliderState>,
    pub(crate) trim_limit: Entity<SliderState>,
    pub(crate) compact_threshold: Entity<SliderState>,
    pub(crate) check_rounds: Entity<SliderState>,
    pub(crate) text_fields: crate::settings_modal::text_fields::TextFields,
}

impl SettingsInputs {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let preferences = agent::store::load_preferences();
        let saved_port = if preferences.mcp_port == 0 { String::new() } else { preferences.mcp_port.to_string() };
        let backdrop_blur = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(crate::empty_chat_backdrop::blur_percent() as f32));
        cx.subscribe(&backdrop_blur, |_, event: &SliderEvent, cx| {
            if let SliderEvent::Release(value) = event {
                let mut preferences = agent::store::load_preferences();
                preferences.backdrop_blur_percent = Some(value.end().round() as u8);
                agent::store::save_preferences(&preferences);
                cx.refresh_windows();
            }
        })
        .detach();
        Self {
            text_fields: crate::settings_modal::text_fields::TextFields::new(window, cx),
            backdrop_blur,
            repo_map_budget: crate::context_settings::budget_slider_state(cx),
            trim_limit: crate::context_settings::trim_limit_slider_state(cx),
            compact_threshold: crate::context_settings::compact_threshold_slider_state(cx),
            check_rounds: crate::context_settings::check_rounds_slider_state(cx),
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Search settings")),
            keyboard_search: cx.new(|cx| InputState::new(window, cx).placeholder("Search shortcuts")),
            account_search: cx.new(|cx| InputState::new(window, cx).placeholder("Search name or email")),
            mcp_port: cx.new(|cx| InputState::new(window, cx).placeholder(paths::DEFAULT_MCP_PORT.to_string()).default_value(saved_port)),
            local_mysql: cx.new(|cx| InputState::new(window, cx).placeholder("Path to mysql.exe").default_value(preferences.local_mysql.clone())),
            new_workspace: cx.new(|cx| InputState::new(window, cx).placeholder("New workspace name, e.g. Work")),
            kaggle_paste: cx.new(|cx| InputState::new(window, cx).placeholder("Paste BASE_URL=… API_KEY=… from the notebook").masked(true)),
        }
    }
}

/// One setting row: title and description left, the control right. Put rows in `settings_card`.
pub(crate) fn setting_row(label: &str, description: &str, control: impl IntoElement, cx: &App) -> AnyElement {
    settings_row(label.to_string(), description.to_string(), control, cx).into_any_element()
}

/// Words a search for this page also matches, besides its name (the setting titles inside it).
pub(crate) fn tab_keywords(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::Look => "theme dark light mode dock side panel colour color corners radius sharp soft round",
        SettingsTab::Editor => "word wrap format on save prettier upload on save inline blame sticky scroll minimap language font size family line height tab size spaces cursor blink indent bracket guides trim whitespace final newline line endings encoding paste zoom wheel files exclude hide search exclude terminal shell git fetch",
        SettingsTab::Notifications => "windows notifications voice replies start with windows startup sounds volume test",
        SettingsTab::Voice => "voice speech speak read aloud dictate microphone mic piper whisper elevenlabs text to speech",
        SettingsTab::Keyboard => "keyboard shortcuts keys bindings hotkeys commands",
        SettingsTab::Accounts => "account login worker kaggle provider",
        SettingsTab::ApiKeys => "api key opencode provider nvidia cloudflare",
        SettingsTab::Models => "model default agent account provider new thread keep warm ready smart routing plan cheap strong team leader helper growth",
        SettingsTab::RulesPrompts => "rules prompts instructions saved prompts",
        SettingsTab::Projects => "project folder remote server database",
        SettingsTab::Workspaces => "workspace group personal",
        SettingsTab::Servers => "server connector ssh sftp",
        SettingsTab::Databases => "database mysql connection",
        SettingsTab::McpServers => "mcp server tools",
        SettingsTab::LanguageServers => "language server lsp rust typescript python code help",
        SettingsTab::ImportExport => "export import share settings backup vs code vscode cursor vscodium windsurf snippets",
        SettingsTab::Advanced => "port mysql.exe developer dev mcp mirai-mcp data folder",
        SettingsTab::Logs => "log logs crash error debug mirai.log crash.log",
        SettingsTab::Updates => "updates update mode automatic notify off version",
    }
}

mod logs_page;
mod pages;
mod save_import;
mod pickers;
pub(crate) use pickers::*;
