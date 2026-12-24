//! The open thread: a header, the conversation (each reply's steps folded), then the composer with the account
//! and model chips.
//! Messages follow Zed's agent panel: user turns in a card, agent text as markdown, tools as one-line rows.

use agent::changes::DiffLineKind;
use agent::thread::ThreadState;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use crate::{MiraiWindow, muted_row, short_folder_name};

#[path = "thread_empty_state.rs"]
mod thread_empty_state;
#[path = "thread_snapshot_cache.rs"]
mod thread_snapshot_cache;

/// A second click on Revert must come within this time, else the first click is forgotten.
const REVERT_CONFIRM_SECONDS: u64 = 4;

/// Everything the view needs from the thread, copied out of the hub.
pub(crate) struct ThreadSnapshot {
    pub id: String,
    pub cwd: String,
    pub agent_name: String,
    pub provider: String,
    pub model: Option<String>,
    pub models: std::sync::Arc<Vec<(String, String)>>,
    pub effort: Option<String>,
    pub efforts: Vec<String>,
    pub item_count: usize,
    pub has_user_message: bool,
    /// Worker threads of this thread that are running now.
    pub running_workers: usize,
    pub state: ThreadState,
    pub plan: std::sync::Arc<Vec<(String, String)>>,
    pub changes: Vec<agent::changes::FileChange>,
    pub session_ready: bool,
    pub session_opening: bool,
    /// The account must log in before a session opens.
    pub needs_sign_in: bool,
    pub running_seconds: Option<u64>,
    pub context: String,
    pub context_used: Option<u64>,
    pub context_window: Option<u64>,
    /// The agent has its own /compact command.
    pub can_compact: bool,
    pub has_session_file: bool,
    pub archived: bool,
    /// Smart routing on for this thread (its own switch, else the Settings one).
    pub smart_routing: bool,
    pub follow_ups: Vec<crate::follow_ups::FollowUp>,
    pub pending_permission: Option<agent::acp::PermissionRequest>,
    pub modes: Vec<agent::acp::SessionMode>,
    pub current_mode: Option<String>,
    /// What the agent may do without asking.
    pub access: agent::access::AccessLevel,
}

/// The diff lines are copied only while the Changes view draws them; the header and info panel need the counts.
fn changed_file_for_view(change: &agent::changes::FileChange, with_lines: bool) -> agent::changes::FileChange {
    agent::changes::FileChange {
        path: change.path.clone(),
        added: change.added,
        removed: change.removed,
        lines: if with_lines { change.lines.clone() } else { Vec::new() },
        from_disk: change.from_disk,
    }
}

impl MiraiWindow {
    pub(crate) fn thread_snapshot(&self) -> Option<std::rc::Rc<ThreadSnapshot>> {
        let hub = self.hub.read();
        let revision = hub.revision();
        let selected_id = self.selected_thread.as_deref()?;
        let Some(thread) = hub.thread(selected_id) else {
            thread_snapshot_cache::clear_cached_snapshot();
            return None;
        };
        let slot = hub.pool.agent(thread.agent_index);
        let running_seconds = thread.running_for().map(|running| running.as_secs());
        let needs_sign_in = crate::sign_in_needed::thread_needs_sign_in(thread, &slot);
        let running_workers = hub.threads.iter().filter(|worker| worker.parent_thread_id.as_deref() == Some(thread.id.as_str()) && worker.state == ThreadState::Running).count();
        let key = thread_snapshot_cache::SnapshotKey {
            hub_revision: revision,
            thread_id: thread.id.clone(),
            show_changes: self.show_changes,
            running_seconds,
            needs_sign_in,
            running_workers,
        };
        if let Some(cached) = thread_snapshot_cache::cached_snapshot(&key) {
            return Some(cached);
        }
        thread_snapshot_cache::retain_thread_lists(&thread.id);
        let context = match (thread.context.used_tokens, thread.context.window_tokens) {
            (Some(used), Some(window)) if window > 0 => format!("{}k / {}k", used / 1000, window / 1000),
            (Some(used), _) => format!("{}k tokens", used / 1000),
            _ => String::new(),
        };
        let snapshot = std::rc::Rc::new(ThreadSnapshot {
            id: thread.id.clone(),
            cwd: thread.cwd.clone(),
            agent_name: slot.spec.display_name.clone(),
            provider: slot.spec.provider.clone(),
            model: thread.model.clone().or_else(|| thread.wanted_model.clone()),
            models: thread_snapshot_cache::shared_models(&thread.id, &thread.models),
            effort: thread.effort.clone(),
            efforts: thread.efforts.clone(),
            item_count: thread.items.len(),
            has_user_message: thread.items.iter().any(|item| matches!(item, agent::thread::ChatItem::User(_))),
            running_workers,
            state: if thread.queued_prompt.is_some() { ThreadState::Running } else { thread.state },
            plan: thread_snapshot_cache::shared_plan(&thread.id, &thread.plan),
            changes: thread.changes.iter().map(|change| changed_file_for_view(change, self.show_changes)).collect(),
            session_ready: thread.session_id.is_some(),
            session_opening: thread.session_opening,
            needs_sign_in,
            running_seconds,
            context,
            context_used: thread.context.used_tokens,
            context_window: thread.context.window_tokens,
            can_compact: thread.commands.iter().any(|command| command.name == "compact"),
            has_session_file: thread.session_file.is_some(),
            archived: thread.archived,
            smart_routing: thread.route_override.unwrap_or_else(agent::routing_prefs::smart_routing_enabled),
            follow_ups: thread.follow_ups.iter().enumerate().map(|(index, text)| crate::follow_ups::FollowUp { text: text.clone(), after_turn: thread.waits_for_end(index) }).collect(),
            pending_permission: thread.pending_permission.clone(),
            modes: thread.modes.clone(),
            current_mode: thread.current_mode.clone(),
            access: thread.access,
        });
        thread_snapshot_cache::store_snapshot(key, snapshot.clone());
        Some(snapshot)
    }

    pub(crate) fn render_thread_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        if self.new_terminal_page_selected() {
            return self.render_new_terminal_page(cx);
        }
        if self.new_team_page_selected() {
            return v_flex().size_full().bg(theme.background).children(self.render_new_team_page());
        }
        if self.selected_thread.as_deref().and_then(crate::terminal_thread_rows::raw_id).is_some() {
            return self.render_terminal_thread_page(window, cx);
        }
        let Some(snapshot) = self.thread_snapshot() else {
            // No thread yet: the tab row still shows when extensions are open on the right, so they stay reachable.
            let header = (!self.open_dock_ext_tabs(cx).is_empty()).then(|| self.render_terminal_header(cx));
            return v_flex().size_full().bg(theme.background).children(header).child(self.render_welcome(cx)).child(self.render_composer(None, window, cx));
        };
        let thread = snapshot.as_ref();
        // Warm the worker thread's session proactively so models/modes load before
        // the user clicks the model/mode/effort pills in the composer.
        self.warm_shown_worker(cx);
        let switched_thread = self.last_shown_thread.as_deref() != Some(thread.id.as_str());
        let new_items = thread.item_count != self.last_item_count;
        if switched_thread || new_items {
            self.last_item_count = thread.item_count;
            self.last_shown_thread = Some(thread.id.clone());
        }
        self.messages.show(Some(&thread.id));
        self.messages.sync();
        let room = self.open_team_room().and_then(|leader_thread_id| self.team_copy(&leader_thread_id));
        if let Some(team) = room {
            let conversation = v_flex().flex_1().min_w_0().h_full().child(self.render_team_room(&team, cx)).children(self.render_team_composer(&team, window, cx));
            return v_flex().size_full().relative().bg(theme.background).capture_key_down(cx.listener(Self::on_composer_key_down)).capture_action(cx.listener(Self::on_suggestions_move_up)).capture_action(cx.listener(Self::on_suggestions_move_down)).child(self.render_thread_header(&thread, cx)).child(h_flex().flex_1().min_h_0().w_full().child(conversation));
        }
        let body = if self.show_changes { self.render_changes(&thread, cx).into_any_element() } else { self.render_messages(&thread, cx).into_any_element() };
        let team_bar = self.team_summary(&thread.id).map(|summary| self.render_team_bar(&summary, cx));
        let bottom = v_flex().w_full().children(team_bar).child(self.render_composer(Some(&thread), window, cx)).into_any_element();
        let conversation = v_flex().flex_1().min_w_0().h_full().child(body).child(bottom);
        let info = self.show_thread_info.then(|| self.render_thread_info(&thread, cx));
        let backdrop_settings = crate::empty_chat_backdrop::BackdropSettings::load();
        let backdrop = if !thread.has_user_message {
            backdrop_settings.empty_enabled.then(|| crate::empty_chat_backdrop::empty_chat_backdrop_with(backdrop_settings, cx))
        } else {
            crate::empty_chat_backdrop::thread_backdrop_with(backdrop_settings, &thread.id, cx)
        };
        v_flex()
            .size_full()
            .relative()
            .bg(theme.background)
            .children(backdrop)
            .capture_key_down(cx.listener(Self::on_composer_key_down))
            .capture_action(cx.listener(Self::on_suggestions_move_up))
            .capture_action(cx.listener(Self::on_suggestions_move_down))
            .child(self.render_thread_header(&thread, cx))
            .child(h_flex().flex_1().min_h_0().w_full().child(conversation).children(info))
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (agent_name, folder) = {
            let hub = self.hub.read();
            let agent_name = (hub.default_agent < hub.pool.agent_count()).then(|| hub.agent_name(hub.default_agent));
            (agent_name, hub.working_folder.clone())
        };
        let backdrop_settings = crate::empty_chat_backdrop::BackdropSettings::load();
        let backdrop = backdrop_settings.empty_enabled.then(|| crate::empty_chat_backdrop::empty_chat_backdrop_with(backdrop_settings, cx));
        let starter_chips = self.render_starter_chips(cx);
        let theme = cx.theme();
        let text_block = v_flex()
            .items_center()
            .gap_2()
            .child(crate::mirai_mark::mirai_mark(px(44.), cx).opacity(0.8))
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("Mirai"))
            .child(div().text_sm().text_color(theme.muted_foreground).child("Save memory. Work more."))
            .child(div().text_sm().text_color(theme.muted_foreground).child(match agent_name {
                Some(agent_name) => format!("Type below to start a thread on {agent_name} in {}.", short_folder_name(&folder)),
                None => "No agent accounts yet. Add one in Settings → Accounts.".to_string(),
            }))
            .child(div().pt_2().child(starter_chips));
        v_flex()
            .relative()
            .flex_1()
            .children(backdrop)
            .items_center()
            .justify_center()
            .child(readable_halo(text_block, theme.background))
    }

}

/// A soft, borderless glow in the page colour behind text, so it reads over the ASCII backdrop.
fn readable_halo(content: impl IntoElement, background: Hsla) -> impl IntoElement {
    div()
        .px_8()
        .py_6()
        .rounded(px(48.))
        .bg(background.opacity(0.82))
        .shadow(vec![BoxShadow { color: background.opacity(0.9), offset: point(px(0.), px(0.)), blur_radius: px(48.), spread_radius: px(24.), inset: false }])
        .child(content)
}

impl MiraiWindow {
    /// Left: the thread as a tab. Right: workers, diff, and a menu holding everything else.
    fn render_thread_header(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let hub = self.hub.clone();
        let thread_id = thread.id.clone();
        let added: usize = thread.changes.iter().map(|change| change.added).sum();
        let removed: usize = thread.changes.iter().map(|change| change.removed).sum();
        let tabs = self.render_thread_tabs(cx);
        let workers = (thread.running_workers > 0).then(|| {
            h_flex()
                .gap_1()
                .items_center()
                .text_color(theme.muted_foreground)
                .child(format!("{} worker{}", thread.running_workers, if thread.running_workers == 1 { "" } else { "s" }))
        });
        let diff_label = (!thread.changes.is_empty()).then(|| format!("Diff +{added} −{removed}"));
        let show_changes = self.show_changes;
        h_flex()
            .h(px(32.))
            .flex_none()
            .pr_1()
            .gap_1()
            .items_center()
            .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .bg(theme.tab_bar)
            .child(tabs)
            .children(workers)
            .child(header_icon("thread-menu", ui::mirai_icon("more"), "More", false, cx).dropdown_menu({
                let hub = hub.clone();
                let archived = thread.archived;
                let view = cx.entity();
                let show_info = self.show_thread_info;
                let host = short_folder_name(&thread.cwd);
                let context = thread.context.clone();
                let has_session_file = thread.has_session_file;
                move |menu, _, _| {
                    let archive_hub = hub.clone();
                    let export_hub = hub.clone();
                    let delete_hub = hub.clone();
                    let (archive_id, export_id, delete_id, rename_id) = (thread_id.clone(), thread_id.clone(), thread_id.clone(), thread_id.clone());
                    let (info_view, rename_view, continue_view) = (view.clone(), view.clone(), view.clone());
                    let continue_id = thread_id.clone();
                    let mut menu = menu.item(PopupMenuItem::new(format!("Host: {host}")).disabled(true));
                    if !context.is_empty() {
                        menu = menu.item(PopupMenuItem::new(format!("Context: {context}")).disabled(true));
                    }
                    if has_session_file {
                        menu = menu.item(PopupMenuItem::new("Continue in new thread").on_click(move |_, _, cx| continue_view.update(cx, |this, cx| this.continue_in_new_thread(continue_id.clone(), cx))));
                    }
                    menu = menu.separator()
                        .item(PopupMenuItem::new("Thread details").checked(show_info).on_click(move |_, _, cx| {
                            info_view.update(cx, |this, cx| {
                                this.show_thread_info = !this.show_thread_info;
                                this.save_layout_now();
                                cx.notify();
                            });
                        }));
                    if let Some(label) = diff_label.clone() {
                        let diff_view = view.clone();
                        menu = menu.item(PopupMenuItem::new(label).checked(show_changes).on_click(move |_, _, cx| {
                            diff_view.update(cx, |this, cx| {
                                this.show_changes = !this.show_changes;
                                cx.notify();
                            });
                        }));
                    }
                    if voice::is_enabled() {
                        let reading = voice::thread_reads(&thread_id);
                        let read_id = thread_id.clone();
                        menu = menu.item(PopupMenuItem::new("Read replies aloud").checked(reading).on_click(move |_, window, _| {
                            voice::set_thread_reading(&read_id, !reading);
                            if reading {
                                voice::stop_playing();
                            }
                            window.refresh();
                        }));
                    }
                    menu.separator()
                        .item(PopupMenuItem::new("Rename…").on_click(move |_, window, cx| {
                            rename_view.update(cx, |this, cx| this.rename_thread(rename_id.clone(), window, cx));
                        }))
                        .item(PopupMenuItem::new(if archived { "Show in list" } else { "Archive" }).on_click(move |_, _, _| {
                            archive_hub.send(HubCall::ThreadArchive { thread_id: archive_id.clone(), archived: !archived })
                        }))
                        .item(PopupMenuItem::new("Export to _Memory/threads").on_click(move |_, _, _| {
                            export_hub.send(HubCall::ThreadExport { thread_id: export_id.clone(), folder: None })
                        }))
                        .separator()
                        .item(PopupMenuItem::new("Delete").on_click(move |_, _, _| {
                            agent::sounds::play(agent::sounds::Sound::Deleted);
                            delete_hub.send(HubCall::ThreadDelete { thread_id: delete_id.clone() });
                        }))
                }
            }))
            .child(self.render_new_thread_button(cx))
    }

    fn render_messages(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if thread.item_count == 0 {
            return self.render_empty_thread(thread.session_ready, cx).into_any_element();
        }
        let running = thread.state == ThreadState::Running;
        let row = |content: AnyElement| h_flex().w_full().px_4().justify_center().child(div().w_full().max_w(ui::synara::CHAT_MAX_WIDTH).py_1().child(content));
        let plan = (!thread.plan.is_empty()).then(|| row(ui::plan(&thread.plan, cx).into_any_element()));
        let working = thread.running_seconds.filter(|_| running).map(|seconds| row(ui::working_line(seconds, cx)));
        v_flex().flex_1().min_h_0().child(self.messages.element(|this: &mut Self| &mut this.messages, cx)).children(plan).children(working).into_any_element()
    }

    fn render_changes(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut column = v_flex().w_full().px_4().py_3().gap_3();
        if thread.state == ThreadState::Running {
            column = column.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("Live: updates while the worker writes"),
            );
        }
        if thread.changes.is_empty() {
            column = column.child(muted_row("No file changes yet.", cx));
        }
        for change in &thread.changes {
            let mut lines = v_flex().font_family(theme.mono_font_family.clone()).text_xs();
            for (kind, text) in &change.lines {
                let (prefix, color, background) = match kind {
                    DiffLineKind::Added => ("+", theme.success, Some(theme.success.opacity(0.12))),
                    DiffLineKind::Removed => ("-", theme.danger, Some(theme.danger.opacity(0.12))),
                    DiffLineKind::Context => (" ", theme.muted_foreground, None),
                    DiffLineKind::Hunk => ("@", theme.info, None),
                };
                lines = lines.child(
                    div().px_2().text_color(color).when_some(background, |line, background| line.bg(background)).child(format!("{prefix} {text}")),
                );
            }
            column = column.child(
                v_flex()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(ui::kit::tokens::radius_lg())
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .px_2()
                            .py_1()
                            .gap_2()
                            .bg(theme.muted)
                            .text_xs()
                            .child(
                                div()
                                    .id(SharedString::from(format!("change-path-{}", change.path)))
                                    .flex_1()
                                    .truncate()
                                    .cursor_pointer()
                                    .hover(|style| style.underline())
                                    .child(hub::relative_path(&change.path, &thread.cwd))
                                    .on_click({
                                        let path = change.path.clone();
                                        cx.listener(move |this, _, window, cx| this.open_reference(&path, window, cx))
                                    }),
                            )
                            .when(change.from_disk, |row| {
                                row.child(div().text_color(theme.muted_foreground).child("from disk").id(SharedString::from(format!("disk-{}", change.path))).tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new("Read from the file: git diff when the file is in git, else the whole file").build(window, cx)
                                }))
                            })
                            .child(div().text_color(theme.success).child(format!("+{}", change.added)))
                            .child(div().text_color(theme.danger).child(format!("-{}", change.removed)))
                            .child({
                                let confirming = self.pending_revert.as_deref() == Some(change.path.as_str());
                                let (path, thread_id) = (change.path.clone(), thread.id.clone());
                                Button::new(SharedString::from(format!("revert-{}", change.path)))
                                    .ghost()
                                    .label(if confirming { "Click again to revert" } else { "Revert" })
                                    .tooltip("Put this file back as it was before the thread (git checkpoint, else the last commit)")
                                    .on_click(cx.listener(move |this, _, _, cx| this.revert_file(path.clone(), thread_id.clone(), cx)))
                            })
                            .child(Button::new(SharedString::from(format!("zed-{}", change.path))).ghost().label("Open in Zed").on_click({
                                let path = change.path.clone();
                                let hub = self.hub.clone();
                                move |_, _, _| {
                                    if let Err(error) = zed_bridge::open_in_zed(&path) {
                                        hub.read().notice.replace(format!("could not open Zed: {error}"));
                                    }
                                }
                            })),
                    )
                    .child(lines),
            );
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(div().id("thread-changes").size_full().overflow_y_scroll().track_scroll(&self.changes_scroll).child(column))
            .vertical_scrollbar(&self.changes_scroll)
    }
}

impl MiraiWindow {
    /// First click arms, second click writes the old text back (or deletes a file the thread created).
    fn revert_file(&mut self, path: String, thread_id: String, cx: &mut Context<Self>) {
        if self.pending_revert.as_deref() != Some(path.as_str()) {
            self.pending_revert = Some(path.clone());
            self.forget_revert_after_delay(path, cx);
            cx.notify();
            return;
        }
        self.pending_revert = None;
        let file = std::path::PathBuf::from(&path);
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let working = cx.background_spawn(async move { revert_file_on_disk(&file, &thread_id) });
        cx.spawn(async move |this, cx| {
            let outcome = working.await;
            this.update(cx, |this, cx| {
                this.hub.read().notice = Some(match outcome {
                    Ok(done) => format!("{name}: {done}"),
                    Err(error) => format!("could not revert {name}: {error}"),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn forget_revert_after_delay(&self, path: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(REVERT_CONFIRM_SECONDS)).await;
            this.update(cx, |this, cx| {
                if this.pending_revert.as_deref() == Some(path.as_str()) {
                    this.pending_revert = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

/// Runs git and writes the file: call it off the UI thread.
fn revert_file_on_disk(file: &std::path::Path, thread_id: &str) -> Result<&'static str, String> {
    let before = office::git_checkpoints::text_before_thread(file, thread_id).or_else(|| office::git_checkpoints::text_at_head(file));
    match before {
        None => Err("not in a git repository, so there is no earlier copy".to_string()),
        Some(text) if text.is_empty() => std::fs::remove_file(file).map(|_| "removed (the thread created it)").map_err(|error| error.to_string()),
        Some(text) => std::fs::write(file, text).map(|_| "reverted").map_err(|error| error.to_string()),
    }
}

/// A quiet icon button of the thread header: muted 16 px glyph, square corners, row hover.
fn header_icon(id: &'static str, icon: Icon, tooltip: &'static str, selected: bool, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .with_size(px(28.))
        .rounded(ui::kit::tokens::button_radius())
        .icon(icon.size(ui::kit::tokens::ICON).text_color(cx.theme().muted_foreground))
        .tooltip(tooltip)
        .selected(selected)
}


