//! The message box under a thread, like Zed's message editor: text, then a footer with
//! templates, voice, and send or stop. Typing `@` opens the file picker above the box.

use agent::thread::ThreadState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

#[path = "attachment_chips.rs"]
mod attachment_chips;
#[path = "compact_banner.rs"]
mod compact_banner;
#[path = "context_ring.rs"]
mod context_ring;
#[path = "composer_provider.rs"]
mod composer_provider;
#[path = "composer_drafts.rs"]
mod composer_drafts;

use crate::composer_kit;
use crate::file_picker::{self, Suggestion};
use crate::symbol_mentions;
use crate::table_mentions;
use crate::token_counter;
use crate::thread_extras;
use crate::thread_view::ThreadSnapshot;
use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn render_composer(&self, thread: Option<&ThreadSnapshot>, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let composer_focus = self.composer.read(cx).focus_handle(cx);
        let focused = composer_focus.is_focused(window);
        let lost_focus_to_nothing = !focused && window.focused(cx).is_none() && self.composer_had_focus.get();
        self.composer_had_focus.set(focused || lost_focus_to_nothing);
        if lost_focus_to_nothing || self.composer_focus_wanted.take() {
            window.focus(&composer_focus, cx);
        }
        self.sync_composer_draft(thread.map(|thread| thread.id.as_str()), window, cx);
        let running = thread.is_some_and(|thread| thread.state == ThreadState::Running);
        let thread_id = thread.map(|thread| thread.id.clone());
        let hint = match thread {
            Some(thread) if running => format!("{} is working", thread.agent_name.split(" · ").next().unwrap_or_default()),
            Some(_) => String::new(),
            None => "starts a new thread".to_string(),
        };
        let mut controls = thread.map(|thread| self.render_session_controls(thread, cx)).unwrap_or_default();
        // Each control shows only when the agent offered it: modes (approval), then quota news.
        if let Some(thread) = thread.filter(|thread| thread.modes.len() > 1) {
            let mode_pill = thread_extras::render_mode_pill("thread-mode", self.hub.clone(), thread.id.clone(), thread.modes.clone(), thread.current_mode.clone(), cx);
            controls.push(div().flex_none().child(mode_pill).into_any_element());
        }
        if let Some(thread) = thread {
            controls.extend(self.render_quota_hint(&thread.id, cx));
        }
        let commands = self.matching_commands(cx);
        let permission = thread.and_then(|thread| thread.pending_permission.as_ref()).map(|request| thread_extras::render_permission(request, Self::answer_permission, cx));
        let has_text = !self.composer.read(cx).value().trim().is_empty();
        let routing_state = thread.map(|thread| (thread.id.clone(), thread.smart_routing));
        let send = composer_kit::send_button("send-or-stop", running, has_text, &theme).on_click(cx.listener(move |this, _, window, cx| match (running, thread_id.clone()) {
            (true, Some(thread_id)) => {
                agent::sounds::play(agent::sounds::Sound::Cancelled);
                this.hub.send(HubCall::StopThread { thread_id })
            }
            _ => this.send_and_remember(window, cx),
        }));
        let context_ring = thread.and_then(|thread| match (thread.context_used, thread.context_window) {
            (Some(used), Some(window_tokens)) if window_tokens > 0 => Some(context_ring::context_ring(self.hub.clone(), thread.id.clone(), used, window_tokens, thread.can_compact, &theme)),
            _ => None,
        });
        let compact_offer = thread
            .filter(|thread| thread.can_compact && compact_banner::should_show(thread.context_used, thread.context_window, agent::context_prefs::compact_threshold_percent(), thread.state == ThreadState::Running))
            .map(|thread| compact_banner::banner(self.hub.clone(), thread.id.clone(), &theme));
        let composer_text = self.composer.read(cx).value().to_string();
        let token_count = token_counter::draft_tokens(&composer_text, &self.mention_folder());
        let attachment_chips = attachment_chips::chip_row(
            attachment_chips::attached_paths(&composer_text)
                .into_iter()
                .enumerate()
                .map(|(index, path)| {
                    let composer = self.composer.clone();
                    let removed_path = path.clone();
                    attachment_chips::chip(index, &path, &theme, move |_, window, cx| {
                        composer.update(cx, |input, cx| {
                            let text = attachment_chips::without_reference(&input.value(), &removed_path);
                            input.set_value(text, window, cx);
                        })
                    })
                    .into_any_element()
                })
                .collect(),
        );
        let composer = self.composer.clone();
        let edit: crate::follow_ups::EditFollowUp = std::rc::Rc::new(move |text, window, cx| composer.update(cx, |composer, cx| composer.set_value(text, window, cx)));
        let queued = thread.and_then(|thread| crate::follow_ups::render_follow_ups("thread", &thread.id, &thread.follow_ups, running, &self.hub, edit, cx));
        let placeholder_hint = (!hint.is_empty()).then(|| div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(hint));
        let control_gap = if composer_kit::is_compact() { px(4.) } else { px(8.) };
        div().w_full().px_4().pb_2().pt_2().child(
            v_flex()
                .w_full()
                .max_w(ui::synara::CHAT_MAX_WIDTH)
                .mx_auto()
                .gap_1()
                .children(permission)
                .children(compact_offer)
                .when(!commands.is_empty(), |column| column.child(thread_extras::render_commands(&commands, self.command_highlight, Self::set_composer_text, cx)))
                .when(commands.is_empty() && !self.file_suggestions.is_empty(), |column| column.child(self.render_file_suggestions(cx)))
                .children(queued)
                .child(composer_kit::composer_frame(
                    "thread-composer-frame",
                    focused,
                    running,
                    &theme,
                    vec![
                        self.render_context_strip(cx).into_any_element(),
                    ]
                    .into_iter()
                    .chain(attachment_chips)
                    .chain([
                        crate::composer_paste::wrap(composer_kit::text_area(&self.composer), &self.composer, "thread-composer-drop").into_any_element(),
                        // Left side shrinks and clips when the panel is narrow; the actions on the right
                        // never shrink, so Send always stays on screen.
                        composer_kit::control_row()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .gap(control_gap)
                                    .items_center()
                                    .child(self.render_plus_button(routing_state, &theme, cx))
                                    .children(controls)
                                    .child(div().flex_1().min_w_0().children(placeholder_hint)),
                            )
                            .child(
                                h_flex()
                                    .flex_none()
                                    .gap(control_gap)
                                    .items_center()
                                    .children(token_counter::counter(token_count, composer_kit::is_compact(), &theme))
                                    .children(context_ring)
                                    .children(crate::composer_mic::mic_button(&self.composer, &theme))
                                    .child(send),
                            )
                            .into_any_element(),
                    ])
                    .collect(),
                )),
        )
    }

    /// "+": routing, attachments, races and templates.
    fn render_plus_button(&self, routing_state: Option<(String, bool)>, theme: &gpui_kit::component::theme::Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let hub = self.hub.clone();
        let draft_routing_on = self.draft_routing.unwrap_or_else(agent::routing_prefs::smart_routing_enabled);
        let project_root = self.project_root.clone();
        let current_text = self.composer.read(cx).value().to_string();
        let open_races: Vec<(String, Entity<crate::race_view::RaceView>)> = self.races.iter().map(|race| (race.read(cx).subtitle(), race.clone())).collect();
        let race_blocker = crate::race_setup::blocker_text(&self.project_root);
        composer_kit::add_button("composer-plus", theme).dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, window, cx| {
            let mut menu = menu.max_h(::theme::sizes::MENU_MAX_HEIGHT).scrollable(true);
            if let Some((thread_id, routing_on)) = routing_state.clone() {
                let hub = hub.clone();
                menu = menu.item(PopupMenuItem::new("Smart routing").checked(routing_on).on_click(move |_, _, _| hub.send(HubCall::ThreadSetRouting { thread_id: thread_id.clone(), on: !routing_on })));
            } else {
                let draft_view = view.clone();
                menu = menu.item(PopupMenuItem::new("Smart routing").checked(draft_routing_on).on_click(move |_, _, cx| {
                    draft_view.update(cx, |this, cx| {
                        this.draft_routing = Some(!draft_routing_on);
                        cx.notify();
                    })
                }));
            }
            let attach_view = view.clone();
            menu = menu.item(PopupMenuItem::new("Attach files…").on_click(move |_, window, cx| attach_view.update(cx, |this, cx| this.attach_files(window, cx))));
            let (race_view, race_project, race_prompt) = (view.clone(), project_root.clone(), current_text.clone());
            for (subtitle, race) in &open_races {
                let (view, race) = (view.clone(), race.clone());
                menu = menu.item(PopupMenuItem::new(format!("Race results: {subtitle}")).on_click(move |_, window, cx| view.update(cx, |this, cx| this.open_race_results(race.clone(), window, cx))));
            }
            let race_label = match race_blocker {
                Some(reason) => format!("Race on 2\u{2013}3 agents ({reason})"),
                None => "Race on 2\u{2013}3 agents".to_string(),
            };
            let race_item = PopupMenuItem::new(race_label).disabled(race_blocker.is_some());
            menu = menu.item(race_item.on_click(move |_, window, cx| race_view.update(cx, |this, cx| this.open_race_setup(race_project.clone(), race_prompt.clone(), None, window, cx))));
            menu = menu.label("Insert a template (~/.mirai/templates)");
            let names = agent::orchestration::template_names();
            if names.is_empty() {
                menu = menu.item(PopupMenuItem::new("No templates yet").disabled(true));
            }
            for name in names {
                let view = view.clone();
                let chosen = name.clone();
                menu = menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| view.update(cx, |this, cx| this.insert_template(&chosen, window, cx))));
            }
            crate::saved_prompts::add_prompt_sections(menu, &view, &project_root, &current_text, window, cx)
        })
    }

    fn attach_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Attach files".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            this.update_in(cx, |this, window, cx| crate::composer_paste::attach_paths(&this.composer, &paths, window, cx)).ok();
        })
        .detach();
    }

    fn render_file_suggestions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut list = v_flex().w_full().py_1().rounded(theme.radius_lg).border_1().border_color(theme.border).bg(theme.popover).shadow_md();
        let highlighted = self.file_highlight.min(self.file_suggestions.len().saturating_sub(1));
        for (position, suggestion) in self.file_suggestions.iter().enumerate() {
            let chosen = suggestion.clone();
            let is_table = suggestion.path.starts_with(table_mentions::PREFIX) && !suggestion.is_folder;
            let is_indexing = suggestion.path == symbol_mentions::INDEXING_ROW;
            let is_symbol = suggestion.path.starts_with(symbol_mentions::PREFIX);
            let icon = ui::mirai_icon(if is_table { "database" } else if is_symbol { "code" } else if suggestion.is_folder { "folder" } else { "file" });
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("file-suggestion-{position}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .px_2()
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .when(position == highlighted && !is_indexing, |row| row.bg(theme.list_active))
                    .when(!is_indexing, |row| row.hover(|style| style.bg(theme.list_hover)))
                    .child(icon.text_color(theme.muted_foreground))
                    .child(div().flex_1().min_w_0().truncate().text_sm().when(is_indexing, |label| label.text_color(theme.muted_foreground)).child(suggestion.path.clone()))
                    .when(position == highlighted && !is_indexing, |row| row.child(div().text_xs().text_color(theme.muted_foreground).child("Enter")))
                    .when(!is_indexing, |row| row.on_click(cx.listener(move |this, _, window, cx| this.choose_file(chosen.clone(), window, cx)))),
            );
        }
        list
    }

    /// The folder `@` paths are relative to: the open thread's, else where new threads open.
    pub(crate) fn mention_folder(&self) -> String {
        let hub = self.hub.read();
        self.selected_thread.as_deref().and_then(|thread_id| hub.thread(thread_id)).map(|thread| thread.cwd.clone()).unwrap_or_else(|| hub.working_folder.clone())
    }

    pub(crate) fn update_file_suggestions(&mut self, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().to_string();
        if self.open_team_room().is_some() {
            let members = self.team_mention_suggestions(&text).filter(|_| !self.file_suggestions_dismissed).unwrap_or_default();
            if members != self.file_suggestions {
                self.file_suggestions = members;
                cx.notify();
            }
            return;
        }
        let query = file_picker::active_query(&text).filter(|_| !self.file_suggestions_dismissed);
        let suggestions = match query {
            Some(query) => {
                let folder = self.mention_folder();
                if folder.is_empty() {
                    Vec::new()
                } else if let Some(filter) = table_mentions::table_filter(query) {
                    self.table_suggestions(&folder, filter, cx)
                } else if let Some(filter) = symbol_mentions::symbol_filter(query) {
                    self.symbol_suggestions(&folder, filter, cx)
                } else {
                    if !query.is_empty() && !query.contains(['/', '\\']) {
                        self.list_project_files(&folder, cx);
                    }
                    let files = self.file_picker.suggestions(&folder, query);
                    self.with_tables_entry(files, query)
                }
            }
            None => Vec::new(),
        };
        if suggestions != self.file_suggestions {
            self.file_suggestions = suggestions;
            cx.notify();
        }
    }

    /// Adds the "Tables" and "Symbols" entries (`table:`, `fn:`; they stay open) when the typed text could still become them.
    fn with_tables_entry(&self, mut suggestions: Vec<Suggestion>, query: &str) -> Vec<Suggestion> {
        for prefix in [symbol_mentions::PREFIX, table_mentions::PREFIX] {
            let entry = Suggestion { path: prefix.to_string(), is_folder: true };
            if query.is_empty() {
                suggestions.insert(0, entry);
            } else if prefix.starts_with(&query.to_lowercase()) {
                suggestions.push(entry);
            }
        }
        suggestions
    }

    fn symbol_suggestions(&mut self, folder: &str, filter: &str, cx: &mut Context<Self>) -> Vec<Suggestion> {
        match symbol_mentions::cached_map(folder) {
            Some((map, stale)) => {
                if stale {
                    self.index_project(folder, cx);
                }
                symbol_mentions::suggestions(&map, filter)
            }
            None => {
                self.index_project(folder, cx);
                vec![Suggestion { path: symbol_mentions::INDEXING_ROW.to_string(), is_folder: false }]
            }
        }
    }

    fn table_suggestions(&mut self, folder: &str, filter: &str, cx: &mut Context<Self>) -> Vec<Suggestion> {
        if let Some(tables) = table_mentions::cached_tables(folder) {
            return table_mentions::table_suggestions(&tables, filter);
        }
        if table_mentions::start_loading(folder) {
            let folder = folder.to_string();
            let loading = cx.background_spawn(async move { table_mentions::load_tables(&folder) });
            cx.spawn(async move |this, cx| {
                loading.await;
                this.update(cx, |this, cx| this.update_file_suggestions(cx)).ok();
            })
            .detach();
        }
        Vec::new()
    }

    fn list_project_files(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.file_picker.start_listing(folder) {
            return;
        }
        let folder = folder.to_string();
        let listing = cx.background_spawn({
            let folder = folder.clone();
            async move { file_picker::list_files(&folder) }
        });
        cx.spawn(async move |this, cx| {
            let files = listing.await;
            this.update(cx, |this, cx| {
                this.file_picker.finish_listing(&folder, files);
                this.update_file_suggestions(cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn choose_file(&mut self, choice: Suggestion, window: &mut Window, cx: &mut Context<Self>) {
        if choice.path == symbol_mentions::INDEXING_ROW {
            return;
        }
        let text = self.composer.read(cx).value().to_string();
        let new_text = file_picker::input_with_choice(&text, &choice);
        self.set_composer_text(new_text, window, cx);
        self.update_file_suggestions(cx);
    }

    fn insert_template(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(template) = agent::orchestration::template_text(name) else { return };
        let text = self.composer.read(cx).value().to_string();
        let new_text = if text.trim().is_empty() { format!("\n\n{}", template.trim()) } else { agent::orchestration::prompt_with_template(&text, &template) };
        self.set_composer_text(new_text, window, cx);
    }

    pub(crate) fn matching_commands(&self, cx: &App) -> Vec<(String, String)> {
        let text = self.composer.read(cx).value().to_string();
        thread_extras::matching_commands(&self.hub, self.selected_thread.as_deref(), &text, &[])
    }

    fn answer_permission(&mut self, request_id: u64, option_id: Option<String>) {
        thread_extras::send_permission_answer(&self.hub, self.selected_thread.clone(), request_id, option_id);
    }

    pub(crate) fn on_composer_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let commands = self.matching_commands(cx);
        let text = self.composer.read(cx).value().to_string();
        match thread_extras::completion_text(&commands, self.command_highlight, &text) {
            Some(completed) => self.set_composer_text(completed, window, cx),
            None => self.send_and_remember(window, cx),
        }
    }

    fn send_and_remember(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_team_room().is_some() {
            self.send_team_post(window, cx);
            return;
        }
        let text = self.composer.read(cx).value().to_string();
        composer_drafts::remember_sent(&composer_drafts::thread_key(self.selected_thread.as_deref()), &text);
        self.send_message(window, cx);
    }

    /// Saves the box text for the thread that was open and shows the draft of the one open now;
    /// also puts a message the user chose to edit back into the box.
    pub(crate) fn sync_composer_draft(&self, thread_id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let current_text = self.composer.read(cx).value().to_string();
        let draft = composer_drafts::switch_to(&composer_drafts::thread_key(thread_id), &current_text);
        let edit_request = chat_transcript::composer_handoff::take_requested_edit();
        if draft.is_none() && edit_request.is_none() {
            return;
        }
        cx.defer_in(window, move |this, window, cx| {
            if let Some(draft) = draft {
                this.composer.update(cx, |composer, cx| composer.set_value(draft, window, cx));
            }
            if let Some(text) = edit_request {
                this.set_composer_text(text, window, cx);
            }
        });
    }

    /// Up and Down walk the sent prompts; Esc on an empty box stops a running reply. True when the key was used.
    fn on_history_or_stop_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.composer.read(cx).focus_handle(cx).is_focused(window) {
            return false;
        }
        let text = self.composer.read(cx).value().to_string();
        let thread_key = composer_drafts::thread_key(self.selected_thread.as_deref());
        let recalled = match key {
            "up" => composer_drafts::recall_older(&thread_key, &text),
            "down" => composer_drafts::recall_newer(&thread_key, &text),
            "escape" => return self.stop_running_reply(&text),
            _ => return false,
        };
        let Some(recalled) = recalled else { return false };
        self.composer.update(cx, |composer, cx| composer.set_value(recalled, window, cx));
        true
    }

    fn stop_running_reply(&self, composer_text: &str) -> bool {
        let Some(thread_id) = self.selected_thread.clone().filter(|_| composer_text.is_empty()) else { return false };
        let running = self.hub.read().thread(&thread_id).is_some_and(|thread| thread.state == ThreadState::Running);
        if running {
            agent::sounds::play(agent::sounds::Sound::Cancelled);
            self.hub.send(HubCall::StopThread { thread_id });
        }
        running
    }

    pub(crate) fn on_composer_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.matching_commands(cx).len();
        let key = event.keystroke.key.as_str();
        let plain_key = !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt && !event.keystroke.modifiers.shift && !event.keystroke.modifiers.platform;
        if count == 0 && plain_key && self.file_suggestions.is_empty() && self.on_history_or_stop_key(key, window, cx) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if count == 0 {
            self.on_file_suggestions_key(key, window, cx);
            return;
        }
        match (thread_extras::highlight_after_key(key, self.command_highlight, count), key) {
            (Some(highlight), _) => self.command_highlight = highlight,
            (None, "tab") => self.on_composer_enter(window, cx),
            (None, "escape") => self.set_composer_text(String::new(), window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn on_file_suggestions_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.file_suggestions.len();
        if count == 0 {
            return;
        }
        match (thread_extras::highlight_after_key(key, self.file_highlight, count), key) {
            (Some(highlight), _) => self.file_highlight = highlight,
            (None, "tab") => {
                let chosen = self.file_suggestions[self.file_highlight.min(count - 1)].clone();
                self.choose_file(chosen, window, cx);
            }
            (None, "escape") => {
                self.file_suggestions_dismissed = true;
                self.file_suggestions.clear();
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn set_composer_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| {
            composer.set_value(text, window, cx);
            composer.focus(window, cx);
        });
    }
}
