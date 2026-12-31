//! Settings pages for the editor, notifications and sounds, keyboard shortcuts, models, rules and prompts,
//! language servers, import and export, and the Kaggle fallback model (a card inside Accounts).

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;
use serde_json::Value;
use ui::kit::settings::{settings_card, settings_page_header, settings_section};
use ui::kit::tokens::{space, text_ui_sm};

use crate::settings_kit::{CONTROL_HEIGHT, empty_list};
use crate::settings_modal::keyed_row;
use crate::settings_view::{mirai_tool, setting_row};
use crate::MiraiWindow;

const KEY_GROUPS: [&str; 4] = ["Files and search", "Panels and views", "Editor", "App"];

fn key_group(label: &str, editor_only: bool) -> &'static str {
    if editor_only {
        return KEY_GROUPS[2];
    }
    let lower = label.to_lowercase();
    let is_files = ["file", "search", "replace", "recent", "project"].iter().any(|word| lower.contains(word)) && !lower.contains("toggle");
    let is_panels = ["toggle", "agents", "usage", "database", "focus", "show", "claude", "problems"].iter().any(|word| lower.contains(word));
    if is_files {
        KEY_GROUPS[0]
    } else if is_panels {
        KEY_GROUPS[1]
    } else {
        KEY_GROUPS[3]
    }
}

/// "ctrl-shift-p" becomes "Ctrl+Shift+P".
fn key_text(binding: &str) -> String {
    binding.split_whitespace().map(chord_text).collect::<Vec<_>>().join(" ")
}

fn chord_text(binding: &str) -> String {
    binding
        .split('-')
        .map(|part| {
            let mut letters = part.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

impl MiraiWindow {
    pub(crate) fn render_editor_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let preferences = agent::store::load_preferences();
        let wrap_switch = Switch::new("editor-wrap").checked(!preferences.editor_no_wrap).on_click(cx.listener(|this, on: &bool, window, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.editor_no_wrap = !*on;
            agent::store::save_preferences(&preferences);
            let wrap = *on;
            this.editor_pane.update(cx, |pane, cx| pane.set_soft_wrap(wrap, window, cx));
            cx.notify();
        }));
        let format_switch = Switch::new("format-on-save").checked(!preferences.format_on_save_off).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.format_on_save_off = !*on;
            agent::store::save_preferences(&preferences);
            let format = *on;
            this.editor_pane.update(cx, |pane, _| pane.set_format_on_save(format));
            cx.notify();
        }));
        let upload_on_save_switch = Switch::new("upload-on-save").checked(preferences.upload_on_save).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.upload_on_save = *on;
            agent::store::save_preferences(&preferences);
            cx.notify();
        }));
        let upload_without_asking_switch = Switch::new("upload-without-asking").checked(preferences.upload_without_asking).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.upload_without_asking = *on;
            agent::store::save_preferences(&preferences);
            cx.notify();
        }));
        let pull_on_open_switch = Switch::new("pull-on-open").checked(!preferences.pull_on_open_off).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.pull_on_open_off = !*on;
            agent::store::save_preferences(&preferences);
            cx.notify();
        }));
        let minimap_switch = Switch::new("editor-minimap").checked(!preferences.editor_minimap_off).on_click(cx.listener(|this, on: &bool, _, cx| this.set_editor_minimap(*on, cx)));
        let local_history_switch = Switch::new("local-history").checked(!preferences.local_history_off).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.local_history_off = !*on;
            agent::store::save_preferences(&preferences);
            cx.notify();
        }));
        let hot_exit_switch = Switch::new("hot-exit").checked(!preferences.hot_exit_off).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.hot_exit_off = !*on;
            agent::store::save_preferences(&preferences);
            cx.notify();
        }));
        let restore = Button::new("restore-editor-defaults").outline().h(CONTROL_HEIGHT).disabled(!self.look_differs_from_defaults()).label("Restore defaults")
            .on_click(cx.listener(|this, _, window, cx| this.restore_look_defaults(window, cx)));
        let mut behaviour_rows = vec![
            keyed_row("editor.wordWrap", "Word wrap", "Long lines wrap at the edge of the editor.", wrap_switch, cx),
            keyed_row("editor.formatOnSave", "Format on save", "Runs Prettier on Ctrl+S (project node_modules, else global npm).", format_switch, cx),
            keyed_row("files.uploadOnSave", "Upload on save", "After saving a server-linked file, upload it. Skips files whose server copy changed.", upload_on_save_switch, cx),
            keyed_row("files.uploadWithoutAsking", "Upload without asking", "Agent uploads skip your approval. Server copies are still backed up; every upload is logged.", upload_without_asking_switch, cx),
            keyed_row("files.pullOnOpen", "Pull and back up server files when opened", "Opening a server-linked file pulls the live copy and backs up the old one. Files with your edits are never overwritten.", pull_on_open_switch, cx),
        ];
        behaviour_rows.push(self.auto_save_setting_row(cx));
        behaviour_rows.push(keyed_row("files.hotExit", "Keep unsaved changes on close", "Closing Mirai, or a crash, keeps unsaved edits and brings them back next time. Off: closing asks to save.", hot_exit_switch, cx));
        behaviour_rows.push(keyed_row("files.localHistory", "Keep local history", "Keeps a copy on every save for 7 days (50 per file). Editor menu, Local history.", local_history_switch, cx));
        behaviour_rows.extend(self.editor_git_setting_rows(cx));
        behaviour_rows.push(keyed_row("editor.minimap", "Minimap", "A small overview of the file on the right edge.", minimap_switch, cx));
        let format_language_rows = self.format_language_rows(cx);
        let key_sections = self.editor_key_sections(cx);
        let terminal_and_git = self.terminal_and_git_sections(cx);
        v_flex()
            .gap_4()
            .child(settings_page_header("Editor", "How files are shown and saved.", restore, cx))
            .child(settings_section("Behaviour", "Applies to every file you open.", settings_card(behaviour_rows, cx), cx))
            .children(key_sections)
            .child(settings_section("Format on save per language", "Each language follows Format on save until you change it.", settings_card(format_language_rows, cx), cx))
            .children(terminal_and_git)
    }

    pub(crate) fn render_notifications_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (notifications, speak_results) = {
            let hub = self.hub.read();
            (hub.notifications, hub.speak_results)
        };
        let autostart = *self.autostart_on.get_or_insert_with(agent::autostart::is_on);
        let notifications_switch = Switch::new("notifications").checked(notifications).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.hub.send(HubCall::SetNotifications { on: *on });
            cx.notify();
        }));
        let speak_switch = Switch::new("speak-results").checked(speak_results).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.hub.send(HubCall::SetSpeakResults { on: *on });
            cx.notify();
        }));
        let autostart_switch = Switch::new("autostart").checked(autostart).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            if let Err(error) = agent::autostart::set(*on) {
                this.hub.read().notice.replace(format!("{error}"));
            }
            this.autostart_on = None;
            cx.notify();
        }));
        let sounds_switch = Switch::new("ui-sounds").checked(agent::sounds::is_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::set_enabled(*on);
            if *on {
                agent::sounds::play(agent::sounds::Sound::ReplyDone);
            }
            cx.notify();
        }));
        let volume = agent::sounds::volume();
        let volume_controls = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(Button::new("sound-volume-down").outline().with_size(CONTROL_HEIGHT).icon(ui::mirai_icon("minus")).tooltip("Quieter").on_click(cx.listener(|_, _, _, cx| {
                agent::sounds::set_volume(agent::sounds::volume().saturating_sub(10));
                cx.notify();
            })))
            .child(div().w(px(40.)).flex().justify_center().child(format!("{volume}%")))
            .child(Button::new("sound-volume-up").outline().with_size(CONTROL_HEIGHT).icon(ui::mirai_icon("plus")).tooltip("Louder").on_click(cx.listener(|_, _, _, cx| {
                agent::sounds::set_volume(agent::sounds::volume().saturating_add(10));
                cx.notify();
            })))
            .child(Button::new("sound-test").outline().h(CONTROL_HEIGHT).label("Test").on_click(|_, _, _| agent::sounds::test()));
        let alert_rows = vec![
            setting_row("Windows notifications", "Work done, failed, limit hit.", notifications_switch, cx),
            setting_row("Voice replies", "Say aloud when a worker finishes (Windows voice).", speak_switch, cx),
            setting_row("Start with Windows", "Open Mirai when you sign in.", autostart_switch, cx),
        ];
        let sound_rows = vec![
            setting_row("UI sounds", "Soft sounds when you send, a reply starts or ends, a worker finishes, an upload ends or something fails.", sounds_switch, cx),
            setting_row("Sound volume", "0 to 100.", volume_controls, cx),
        ];
        v_flex()
            .gap_4()
            .child(settings_page_header("Notifications and sounds", "How Mirai tells you something happened.", div(), cx))
            .child(settings_section("Alerts", "System notifications, spoken replies and startup.", settings_card(alert_rows, cx), cx))
            .child(settings_section("Sounds", "Short sounds for the main events.", settings_card(sound_rows, cx), cx))
    }

    pub(crate) fn render_keyboard_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let query = self.settings_inputs.keyboard_search.read(cx).value().trim().to_lowercase();
        let commands = crate::keymap::commands();
        let problems = crate::keymap::keybinding_problems();
        let file_buttons = h_flex()
            .gap_2()
            .child(Button::new("open-keybindings-file").outline().h(CONTROL_HEIGHT).label("Edit keybindings.json").on_click(cx.listener(|this, _, window, cx| this.on_open_keybindings_file(&crate::keymap::OpenKeybindingsFile, window, cx))))
            .child(Button::new("reload-keybindings").outline().h(CONTROL_HEIGHT).label("Reload").on_click(cx.listener(|this, _, window, cx| this.on_reload_keybindings(&crate::keymap::ReloadKeybindings, window, cx))));
        let mut page = v_flex()
            .gap_4()
            .child(settings_page_header("Keyboard shortcuts", "Every command and the key that runs it. Change keys in keybindings.json, in VS Code's format.", file_buttons, cx))
            .child(div().w(px(260.)).max_w_full().child(Input::new(&self.settings_inputs.keyboard_search).h(CONTROL_HEIGHT).cleanable(true).prefix(ui::mirai_icon("search").small().text_color(cx.theme().muted_foreground))));
        if !problems.is_empty() {
            let rows: Vec<AnyElement> = problems.iter().map(|problem| setting_row(problem, "", div(), cx)).collect();
            page = page.child(settings_section("Entries Mirai skipped", "Fix these in keybindings.json, then press Reload.", settings_card(rows, cx), cx));
        }
        let mut shown_any = false;
        for group in KEY_GROUPS {
            let rows: Vec<AnyElement> = commands
                .iter()
                .filter(|command| key_group(command.label, command.editor_only) == group)
                .filter(|command| {
                    query.is_empty()
                        || command.label.to_lowercase().contains(&query)
                        || command.id.to_lowercase().contains(&query)
                        || command.key.as_ref().is_some_and(|key| key_text(key).to_lowercase().contains(&query))
                })
                .map(|command| {
                    let control = match &command.key {
                        Some(key) => h_flex()
                            .gap_1()
                            .items_center()
                            .when(command.from_user, |row| row.child(div().text_size(text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Yours")))
                            .children(crate::keymap::keystrokes_of(key).into_iter().map(Kbd::new))
                            .into_any_element(),
                        None => div().text_size(text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Not bound").into_any_element(),
                    };
                    setting_row(command.label, &command.id, control, cx)
                })
                .collect();
            if rows.is_empty() {
                continue;
            }
            shown_any = true;
            page = page.child(settings_section(group, "", settings_card(rows, cx), cx));
        }
        if !shown_any {
            let clear = Button::new("keyboard-search-clear").outline().h(CONTROL_HEIGHT).label("Clear search").on_click(cx.listener(|this, _, window, cx| {
                this.settings_inputs.keyboard_search.update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            }));
            page = page.child(empty_list("search", "No shortcut matches.", Some(clear.into_any_element()), cx));
        }
        page
    }

    pub(crate) fn render_models_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<Value> = self.hub.read().agent_rows().into_iter().filter(|row| row.get("provider").and_then(Value::as_str) != Some("claude")).collect();
        let text = |row: &Value, key: &str| row.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let default_name = rows.iter().find(|row| row.get("isDefault").and_then(Value::as_bool) == Some(true)).map(|row| text(row, "name")).unwrap_or_else(|| "None".to_string());
        let choices: Vec<(String, String, bool)> = rows
            .iter()
            .map(|row| (text(row, "id"), text(row, "name"), row.get("isDefault").and_then(Value::as_bool) == Some(true)))
            .collect();
        let view = cx.entity();
        let picker_choices = choices.clone();
        let default_picker = Button::new("default-agent-picker").outline().h(CONTROL_HEIGHT).label(default_name).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu);
            for (agent_id, name, is_default) in picker_choices.clone() {
                let view = view.clone();
                menu = menu.item(PopupMenuItem::new(name).checked(is_default).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        this.hub.send(HubCall::SetDefaultAgent { agent_id: agent_id.clone() });
                        cx.notify();
                    })
                }));
            }
            menu
        });
        let keep_ready = self.hub.read().keep_agents_ready;
        let ready_switch = Switch::new("keep-agents-ready").checked(keep_ready).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.hub.send(HubCall::SetKeepReady { enabled: *on });
            cx.notify();
        }));
        let ready_rows = vec![setting_row(
            "Keep agents ready",
            "The default account keeps a session open, so a new thread's first reply has no start-up wait. Other accounts: Accounts, Keep warm. Uses some memory.",
            ready_switch,
            cx,
        )];
        let mut provider_rows = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for row in &rows {
            let provider = text(row, "provider");
            let model = text(row, "defaultModel");
            if seen.contains(&provider) || model.is_empty() {
                continue;
            }
            seen.push(provider.clone());
            let value = div().max_w(px(240.)).truncate().text_size(text_ui_sm(cx)).font_family(cx.theme().mono_font_family.clone()).text_color(cx.theme().muted_foreground).child(model);
            provider_rows.push(setting_row(crate::accounts_view::provider_label(&provider), "Model a new thread starts on.", value, cx));
        }
        if provider_rows.is_empty() {
            provider_rows.push(div().py(space(3.)).text_size(text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Providers pick their model in the thread.").into_any_element());
        }
        v_flex()
            .gap_4()
            .child(settings_page_header("Models and defaults", "What a new thread starts on.", div(), cx))
            .child(settings_section(
                "New threads",
                "The account a new thread starts on.",
                settings_card(vec![setting_row("Default account", "Used when you start a thread without picking one.", default_picker, cx)], cx),
                cx,
            ))
            .child(settings_section("Start-up", "Warm agents answer the first message sooner.", settings_card(ready_rows, cx), cx))
            .child(settings_section("Default models", "Each provider picks its own. Change the model in the thread.", settings_card(provider_rows, cx), cx))
            .child(self.render_routing_section(cx))
            .child(self.render_token_saving_section(cx))
            .child(self.agent_team_section(cx))
    }

    pub(crate) fn render_rules_prompts_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rules = agent::brain::global_rules();
        let rule_lines = rules.lines().filter(|line| !line.trim().is_empty()).count();
        let summary = match rule_lines {
            0 => "No global rules yet.".to_string(),
            1 => "1 line of global rules.".to_string(),
            count => format!("{count} lines of global rules."),
        };
        let rules_button = Button::new("open-rules-drawer").outline().h(CONTROL_HEIGHT).label("Edit rules").on_click(cx.listener(|this, _, window, cx| crate::rules_view::open_rules_drawer(this, window, cx)));
        let prompts_button = Button::new("open-prompts-drawer").outline().h(CONTROL_HEIGHT).label("Edit prompts").on_click(cx.listener(|this, _, window, cx| this.open_prompts_drawer(window, cx)));
        let prompt_count = crate::saved_prompts::load_prompts(&crate::saved_prompts::global_file()).len();
        let figures = h_flex()
            .w_full()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .child(ui::kit::accounts::figure_card(rule_lines.to_string(), "rule lines", None, "in the global rules".into(), cx))
            .child(ui::kit::accounts::figure_card(prompt_count.to_string(), "saved prompts", None, "global, in the + menu".into(), cx));
        v_flex()
            .gap_4()
            .child(settings_page_header("Rules and prompts", "Instructions every session gets, and saved prompts for the + menu.", div(), cx))
            .when(!ui::kit::settings::search::active(), |page| page.child(figures))
            .child(settings_section(
                "Rules and prompts",
                "Both open in a side drawer.",
                settings_card(
                    vec![
                        setting_row("Rules", &format!("{summary} Project rules are edited in the same drawer."), rules_button, cx),
                        setting_row("Saved prompts", "Reusable prompts, global or per project.", prompts_button, cx),
                    ],
                    cx,
                ),
                cx,
            ))
    }

    pub(crate) fn render_language_servers_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        v_flex().gap_4().child(settings_page_header("Language servers", "Code help in the editor.", div(), cx)).child(self.render_language_servers_body(cx))
    }

    pub(crate) fn render_import_export_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let buttons = h_flex()
            .gap_2()
            .flex_wrap()
            .child(Button::new("export-settings").outline().h(CONTROL_HEIGHT).label("Export…").icon(ui::mirai_icon("arrow-up")).on_click(cx.listener(|this, _, _, cx| this.export_settings(cx))))
            .child(Button::new("import-settings").outline().h(CONTROL_HEIGHT).label("Import…").icon(ui::mirai_icon("arrow-down")).on_click(cx.listener(|this, _, window, cx| this.import_settings(window, cx))));
        let rows = vec![setting_row(
            "Share settings",
            "One JSON file with MCP servers, servers, worker rules, brain notes and look. Secrets, SSH key paths and password-like values are left out.",
            buttons,
            cx,
        )];
        let editors = agent::vscode_import::sources();
        let editor_buttons = h_flex().gap_2().flex_wrap().children(editors.iter().enumerate().map(|(index, source)| {
            Button::new(("import-editor", index))
                .outline()
                .h(CONTROL_HEIGHT)
                .label(format!("From {}", source.name))
                .icon(ui::mirai_icon("arrow-down"))
                .on_click(cx.listener(move |this, _, window, cx| this.import_from_editor(index, window, cx)))
        }));
        let editor_description = if editors.is_empty() {
            "No VS Code, Cursor, VSCodium or Windsurf settings found on this computer."
        } else {
            "Editor settings Mirai has (tab size, wrap, minimap, format and auto save) and your snippets. Extensions, theme and keybindings are listed, not imported yet."
        };
        let editor_rows = vec![setting_row("Import from another editor", editor_description, editor_buttons, cx)];
        v_flex()
            .gap_4()
            .child(settings_page_header("Import and export", "Move your setup to another computer.", div(), cx))
            .child(settings_section("Settings file", "Export writes a file; import merges one in.", settings_card(rows, cx), cx))
            .child(settings_section("VS Code and others", "Only settings the other editor sets are taken; snippets with a name Mirai has are kept.", settings_card(editor_rows, cx), cx))
    }

    /// The Kaggle fallback model as a card inside Accounts: status with a test, and the session paste.
    pub(crate) fn render_kaggle_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (status, checking, failure, checked_at) = {
            let hub = self.hub.read();
            (hub.kaggle_status.clone(), hub.kaggle_checking, hub.kaggle_error.clone(), hub.kaggle_checked_at)
        };
        let failed = failure.is_some() && !checking;
        let status_text = match (&status, checking) {
            (_, true) => "Checking…".to_string(),
            (Some(status), false) if failed && checked_at.is_some() => format!("{} · {}", crate::api_keys_usage::stale_line(checked_at.unwrap_or_default(), agent::quota::now_seconds()), status.base_url),
            (_, false) if failed => crate::api_keys_usage::failure_line(failure.as_deref().unwrap_or_default()),
            (None, false) => "Not checked yet".to_string(),
            (Some(status), false) if status.healthy() => format!("Working · {}", status.base_url),
            (Some(status), false) => format!("Not reachable ({:?} with key) · {}", status.with_key, status.base_url),
        };
        let test_button = Button::new("kaggle-refresh").outline().h(CONTROL_HEIGHT).label(if failed { "Retry" } else { "Test" }).icon(ui::mirai_icon("refresh")).on_click(cx.listener(|this, _, _, _| this.hub.send(HubCall::KaggleRefresh)));
        let paste_control = h_flex().gap_2().items_center().child(div().w(px(220.)).min_w(px(120.)).child(Input::new(&self.settings_inputs.kaggle_paste).h(CONTROL_HEIGHT))).child(
            Button::new("kaggle-switch").outline().h(CONTROL_HEIGHT).label("Switch").on_click(cx.listener(|this, _, window, cx| {
                let pasted = this.settings_inputs.kaggle_paste.read(cx).value().to_string();
                this.settings_inputs.kaggle_paste.update(cx, |input, cx| input.set_value("", window, cx));
                let hub = this.hub.clone();
                cx.spawn(async move |_, _| {
                    let answer = mirai_tool(&hub, "kaggle_switch", serde_json::json!({ "pasted": pasted })).await;
                    let notice = match answer.get("error").and_then(Value::as_str) {
                        Some(error) => format!("kaggle: {error}"),
                        None if answer.get("healthy").and_then(Value::as_bool) == Some(true) => "kaggle switched and working".into(),
                        None => "kaggle saved, but the endpoint test failed".into(),
                    };
                    hub.read().notice.replace(notice);
                    hub.send(HubCall::KaggleRefresh);
                })
                .detach();
            })),
        );
        let rows = vec![
            setting_row("Status", &status_text, test_button, cx),
            setting_row("New session", "Paste BASE_URL and API_KEY from the notebook. Replaces the saved endpoint and restarts OpenCode accounts.", paste_control, cx),
        ];
        settings_section("Kaggle", "Fallback model for when other quotas are used up.", settings_card(rows, cx), cx)
    }

    /// Puts every appearance and editor setting back to its default.
    pub(crate) fn restore_look_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.dark_theme_name = String::new();
        preferences.light_theme_name = String::new();
        preferences.editor_no_wrap = false;
        preferences.format_on_save_off = false;
        preferences.hide_thread_backdrop = false;
        preferences.backdrop_blur_percent = None;
        preferences.working_animation = agent::store::WorkingAnimation::Drive;
        agent::store::save_preferences(&preferences);
        self.settings_inputs.backdrop_blur.update(cx, |slider, cx| slider.set_value(crate::empty_chat_backdrop::DEFAULT_BLUR_PERCENT as f32, window, cx));
        theme::set_theme_names(&preferences.dark_theme_name, &preferences.light_theme_name, cx);
        let showing_dark = theme::is_dark(cx);
        theme::set_dark(showing_dark, cx);
        self.editor_pane.update(cx, |pane, cx| {
            pane.set_soft_wrap(true, window, cx);
            pane.set_format_on_save(true);
        });
        cx.notify();
    }

    pub(crate) fn look_differs_from_defaults(&self) -> bool {
        let preferences = agent::store::load_preferences();
        !preferences.dark_theme_name.is_empty() || !preferences.light_theme_name.is_empty() || preferences.editor_no_wrap || preferences.format_on_save_off || preferences.hide_thread_backdrop || preferences.backdrop_blur_percent.is_some() || preferences.working_animation != agent::store::WorkingAnimation::default()
    }
}
