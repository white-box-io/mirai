use super::*;

impl MiraiWindow {
    pub fn new(hub: HubHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search threads"));
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 12)
                .submit_on_enter(true)
                .placeholder("Ask for a change, or @ a file")
        });
        composer_mic_hotkey(&composer, window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&composer, window, |this, _, event: &InputEvent, window, cx| {
                match event {
                    InputEvent::PressEnter { shift: false, .. } if !this.file_suggestions.is_empty() => {
                        let highlighted = this.file_suggestions[this.file_highlight.min(this.file_suggestions.len() - 1)].clone();
                        this.choose_file(highlighted, window, cx);
                    }
                    InputEvent::PressEnter { shift: false, .. } => this.on_composer_enter(window, cx),
                    InputEvent::Change => {
                        this.command_highlight = 0;
                        this.file_highlight = 0;
                        this.file_suggestions_dismissed = false;
                        this.update_file_suggestions(cx);
                    }
                    _ => {}
                }
            }),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let project_filters = projects_view::ProjectFilters::new(window, cx);
        let mut subscriptions = subscriptions;
        for search in [project_filters.search_input()] {
            subscriptions.push(cx.subscribe(search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }));
        }
        let _ = claude_panel::LAUNCHER_BACKDROP.set(|cx| {
            let settings = crate::empty_chat_backdrop::BackdropSettings::load();
            settings.empty_enabled.then(|| crate::empty_chat_backdrop::empty_chat_backdrop_with(settings, cx))
        });
        let claude_panel = cx.new(|cx| ClaudePanel::new(hub.clone(), window, cx));
        let open_path: ui::OpenPath = {
            let window_handle = cx.entity().downgrade();
            std::sync::Arc::new(move |target, window, cx| {
                window_handle.update(cx, |this, cx| this.open_reference(target, window, cx)).ok();
            })
        };
        ui::set_main_opener(open_path.clone());
        let messages = chat_list::ChatList::new(hub.clone(), open_path, "thread", true, cx);
        let terminal_page = terminal_thread_view::TerminalThreadPage::default();
        let terminal_threads = terminal_thread_rows::TerminalThreadList::load();
        let project_root = hub.read().working_folder.clone();
        let project_panel = cx.new(|cx| ProjectPanel::new(Some(project_root.clone().into()), cx));
        project_panel.update(cx, |panel, _| panel.set_office_probe(|path| office::connection_for(&path.to_string_lossy()).is_some()));
        let git_panel = cx.new(|cx| GitPanel::new(Some(project_root.clone().into()), window, cx));
        let git_graph = cx.new(|cx| GitGraph::new(Some(project_root.clone().into()), window, cx));
        let brain_view = cx.new(|cx| brain_view::BrainView::new(Some(project_root.clone().into()), cx));
        let editor_pane = cx.new(|cx| EditorPane::new().with_theme_watch(cx));
        let search_panel = cx.new(|cx| SearchPanel::new(Some(project_root.clone().into()), window, cx));
        search_panel.update(cx, |panel, _| {
            let editor_pane = editor_pane.clone();
            panel.set_unsaved_probe(move |path, cx| editor_pane.read(cx).is_path_dirty(path));
        });
        editor_pane.update(cx, |pane, _| {
            pane.set_project_root(project_root.clone().into());
            let preferences = agent::store::load_preferences();
            pane.set_lsp_disabled(preferences.lsp_disabled);
            pane.set_soft_wrap_initial(!preferences.editor_no_wrap);
            let tab_size = if preferences.editor_tab_size == 0 { 4 } else { preferences.editor_tab_size };
            pane.set_initial_options(tab_size, preferences.editor_show_whitespace, !preferences.editor_preview_tabs_off);
            pane.set_format_on_save(!preferences.format_on_save_off);
            pane.set_git_options_initial(!preferences.editor_inline_blame_off, !preferences.editor_sticky_scroll_off);
            pane.set_format_languages(preferences.format_on_save_languages.clone());
            pane.set_minimap_initial(!preferences.editor_minimap_off);
        });
        subscriptions.push(cx.observe(&claude_panel, |_, _, cx| cx.notify()));
        subscriptions.push(cx.subscribe(&claude_panel, |this, _, event: &claude_panel::ClaudePanelEvent, cx| this.on_claude_panel_event(event, cx)));
        subscriptions.push(cx.subscribe_in(&project_panel, window, |this, _, event: &ProjectPanelEvent, window, cx| this.on_project_panel_event(event, window, cx)));
        subscriptions.push(cx.subscribe_in(&git_panel, window, |this, _, event: &GitPanelEvent, window, cx| this.on_git_panel_event(event, window, cx)));
        subscriptions.push(cx.subscribe_in(&git_graph, window, |this, _, event: &GitPanelEvent, window, cx| this.on_git_panel_event(event, window, cx)));
        subscriptions.push(cx.subscribe_in(&brain_view, window, |this, _, event: &brain_view::BrainViewEvent, window, cx| match event {
            brain_view::BrainViewEvent::OpenFile(path) => {
                this.page = Page::Thread;
                this.open_file(path.clone(), window, cx);
            }
        }));
        subscriptions.push(cx.subscribe_in(&search_panel, window, |this, _, event: &SearchPanelEvent, window, cx| this.on_search_panel_event(event, window, cx)));
        let mysql = database::MysqlInputs::new(window, cx);
        subscriptions.extend(database::subscribe_database_pickers(&mysql, window, cx));
        subscriptions.push(cx.observe_in(&editor_pane, window, |this, _, window, cx| {
            this.run_pending_ai_edit(window, cx);
            this.show_editor_notice(cx);
            this.reveal_active_file(cx);
            this.refresh_test_marks(cx);
            cx.notify();
        }));
        subscriptions.push(cx.subscribe_in(&editor_pane, window, |this, _, event: &editor_pane::EditorPaneEvent, window, cx| match event {
            editor_pane::EditorPaneEvent::ToggleBreakpoint { path, line } => this.on_toggle_breakpoint(path.clone(), *line, cx),
            editor_pane::EditorPaneEvent::RunSql { sql } => this.run_sql_from_editor(sql.clone(), window, cx),
            editor_pane::EditorPaneEvent::RunTest { name, .. } => this.run_test_from_editor(name.clone(), cx),
            editor_pane::EditorPaneEvent::ShowTestOutput { .. } => this.show_test_output(cx),
        }));
        let todo = cx.new(|cx| todo_view::TodoView::new(hub.clone(), window, cx));
        subscriptions.push(cx.subscribe_in(&todo, window, |this, _, event: &todo_view::TodoEvent, _, cx| match event {
            todo_view::TodoEvent::OpenThread(thread_id) => this.open_thread(thread_id.clone(), cx),
        }));
        let window_id = window.window_handle().window_id();
        ui::animation_gate::set_window_active(window_id, window.is_window_active());
        subscriptions.push(cx.on_release(move |_, _| ui::animation_gate::forget_window(window_id)));
        hub.send(hub::HubCall::SetPrWatchActive { active: ui::animation_gate::window_active() });
        crate::sidebar::move_window_pins_to_hub(hub.clone(), cx);
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            this.main_window_active = window.is_window_active();
            ui::animation_gate::set_window_active(window.window_handle().window_id(), this.main_window_active);
            // Linked pull requests are polled only while a Mirai window has focus.
            this.hub.send(hub::HubCall::SetPrWatchActive { active: ui::animation_gate::window_active() });
            this.mark_open_thread_seen();
            cx.notify();
        }));
        let hub_watch = cx.spawn_in(window, {
            let mut changes = hub.clone();
            async move |this, cx| {
                let mut last_revision: Option<u64> = None;
                while changes.changed().await {
                    let revision = changes.revision();
                    if last_revision == Some(revision) {
                        continue;
                    }
                    last_revision = Some(revision);
                    let updated = this.update_in(cx, |this, window, cx| {
                        this.hub_changes = revision;
                        this.show_upload_approvals(window, cx);
                        this.refresh_thread_uploads(cx);
                        this.note_thread_changes(cx);
                        this.open_command_line_paths(window, cx);
                        if this.page == Page::Todo {
                            this.todo.update(cx, |_, cx| cx.notify());
                        }
                        cx.notify();
                    });
                    if updated.is_err() {
                        break;
                    }
                }
            }
        });
        let mut preferences = agent::store::load_preferences();
        let saved_layout = layout_state::LayoutState::load();
        if let Some(layout) = &saved_layout {
            layout.apply_to(&mut preferences);
        }
        let selected_thread = {
            let hub = hub.read();
            let saved = hub.threads.iter().find(|thread| thread.id == preferences.open_thread && !thread.archived);
            let newest = hub.threads.iter().rev().find(|thread| !thread.archived);
            let saved_terminal = terminal_threads.is_alive(&preferences.open_thread).then(|| preferences.open_thread.clone());
            saved_terminal.or_else(|| saved.or(newest).map(|thread| thread.id.clone()))
        };
        let page = page_from_name(&preferences.open_page);
        let settings_inputs = settings_view::SettingsInputs::new(window, cx);
        subscriptions.push(cx.subscribe(&settings_inputs.search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        subscriptions.push(cx.subscribe(&settings_inputs.keyboard_search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        subscriptions.push(cx.subscribe(&settings_inputs.account_search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        subscriptions.extend(settings_inputs.text_fields.subscribe(window, cx));
        let api_keys = api_keys_view::ApiKeysPage::new(window, cx);
        subscriptions.push(cx.subscribe(&api_keys.search_input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        let extensions = cx.new(|cx| extensions_view::ExtensionsView::new(window, cx));
        subscriptions.push(cx.subscribe(&extensions, |this: &mut Self, _, _: &extensions_view::CloseExtensions, cx| this.show_page(Page::Thread, cx)));
        subscriptions.push(cx.subscribe(&extensions, |this: &mut Self, _, _: &extensions_view::ShowExtensionDetail, cx| this.show_extension_detail(cx)));
        let ext_host = ext_host_ui::ExtHost::global(cx);
        subscriptions.push(cx.subscribe_in(&ext_host, window, |this: &mut Self, host, event: &ext_host_ui::ExtHostEvent, window, cx| this.on_ext_host_event(host, event, window, cx)));
        subscriptions.push(cx.observe(&ext_host, |_, _, cx| cx.notify()));
        let mut dock = right_dock::RightDock::from_preferences(&preferences);
        // The dock's tabs now fill the middle (editor and browser) and the bottom panel (terminals); the middle never closes.
        dock.open = true;
        dock.maximized = saved_layout.as_ref().is_some_and(|layout| layout.dock_maximized);
        let mut this = Self {
            browsers: Default::default(),
            browser_shared: browser_pane::BrowserShared::new(),
            extra_terminals: Default::default(),
            terminal_projects: Default::default(),
            settings_inputs,
            settings_modal: settings_modal::SettingsModal::new(cx),
            update_status: update_status::UpdateStatus::shared(cx),
            api_keys,
            expanded_mcp_servers: Default::default(),
            accounts_ui: accounts_view::AccountsUi::default(),
            project_filters,
            connector_form: connectors_view::ConnectorForm::new(window, cx),
            transfers: transfers::Transfers::default(),
            drawer: None,
            drawer_stack: Vec::new(),
            outline: None,
            outline_open: false,
            outline_in_drawer: false,
            mysql,
            usage: usage_view::UsageState::default(),
            hub,
            remembered_view: (preferences.open_page.clone(), preferences.open_thread.clone()),
            selected_thread,
            thread_tabs: Vec::new(),
            last_toast: None,
            notice_center: notifications::NoticeCenter::new(cx),
            todo,
            extensions,
            ext_host,
            ext_panels: Vec::new(),
            ext_terminals: std::collections::HashMap::new(),
            ext_places: crate::ext_places::load_places(),
            pinned_ext: crate::ext_pins::load_pinned(),
            activity_menus: crate::side_tabs::ActivityMenus::new(cx),
            activity_popover: crate::status_bar::ActivityPopover::new(cx),
            dock_ext: None,
            dock_ext_tabs: Vec::new(),
            dock_ext_memory: crate::ext_dock_tabs::DockExtMemory::load(),
            ext_dragging: false,
            seen_thread_states: Default::default(),
            page,
            search,
            composer,
            claude_panel,
            dock,
            show_sidebar: !preferences.sidebar_hidden,
            project_panel,
            git_panel,
            git_graph,
            brain_view,
            search_panel,
            editor_pane,
            git_diffs: Default::default(),
            side_view: saved_layout.as_ref().map(|layout| layout_regions::SideView::from_key(&layout.side_view)).unwrap_or_default(),
            bottom_open: saved_layout.as_ref().is_some_and(|layout| layout.bottom_open),
            bottom_tab: Default::default(),
            bottom_terminal: saved_layout.as_ref().map_or(right_dock::MAIN_TERMINAL_ID, |layout| layout.bottom_terminal),
            project_focus: Default::default(),
            open_pages: Vec::new(),
            chat_open: !saved_layout.as_ref().is_some_and(|layout| layout.chat_hidden),
            problems_height: preferences.problems_panel_height,
            layout_unsaved: false,
            layout_save_task: None,
            bounds_save_task: None,
            dock_on_left: agent::store::load_preferences().dock_on_left,
            sidebar_search_open: false,
            problems_scroll: ScrollHandle::new(),
            collapsed_problem_files: Default::default(),
            problems_project_scope: false,
            task_runs: Default::default(),
            testing: Default::default(),
            debugger: debugger::DebuggerState { window: Some(window.window_handle()), ..Default::default() },
            git_branch: editor_status::read_git_branch(std::path::Path::new(&project_root)),
            project_root,
            sidebar_width: preferences.sidebar_width,
            claude_panel_width: preferences.claude_panel_width,
            main_layout_state: cx.new(|_| Default::default()),
            applied_panel_widths: Default::default(),
            panel_sync_tries: Default::default(),
            show_changes: false,
            team_room_open: None,
            team_room_scroll: ScrollHandle::new(),
            team_room_newest: std::cell::Cell::new(0),
            team_ui: Default::default(),
            pending_revert: None,
            pending_ask: None,
            change_lines_shown: Default::default(),
            messages,
            terminal_threads,
            terminal_page,
            changes_scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            show_thread_info: saved_layout.as_ref().is_some_and(|layout| layout.thread_info_open),
            picked_threads: Vec::new(),
            expanded_thread_lists: preferences.expanded_thread_lists.clone(),
            folded_groups: Vec::new(),
            recent_cycle: None,
            sort_projects_by_name: preferences.sort_projects_by_name,
            show_all_projects: preferences.sidebar_show_all_projects,
            detailed_threads: preferences.sidebar_detailed_threads,
            select_mode: false,
            visible_thread_order: Vec::new(),
            hub_changes: 0,
            tabs_pruned_revision: None,
            sidebar_cache: None,
            pick_anchor: None,
            main_window_active: window.is_window_active(),
            last_shown_thread: None,
            focus_handle: cx.focus_handle(),
            last_item_count: 0,
            warmed_worker_thread: None,
            file_picker: file_picker::FilePicker::default(),
            file_suggestions: Vec::new(),
            command_highlight: 0,
            file_highlight: 0,
            file_suggestions_dismissed: false,
            composer_had_focus: std::cell::Cell::new(false),
            composer_row_width: Default::default(),
            team_composer_row_width: Default::default(),
            composer_focus_wanted: std::cell::Cell::new(false),
            draft_routing: None,
            draft_choice: Default::default(),
            went_back: None,
            autostart_on: None,
            lsp_commands: None,
            shown_upload_approvals: Default::default(),
            thread_uploads: Default::default(),
            splash: splash::Splash::new(),
            onboarding: onboarding::Onboarding::new(cx),
            _subscriptions: subscriptions,
            _hub_watch: hub_watch,
        };
        this.restore_thread_tabs();
        this.start_settings_watch(window, cx);
        this.start_terminal_thread_watch(cx);
        this.restore_dock_instances(cx);
        this.sync_dock(cx);
        this.start_browser(window, cx);
        this
    }
}

/// Hold right Ctrl to dictate into the message box.
fn composer_mic_hotkey(composer: &Entity<TextareaState>, window: &Window, cx: &mut App) {
    composer_input::push_to_talk::watch_right_ctrl(composer.clone(), window, cx);
}
