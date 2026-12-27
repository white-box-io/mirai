//! The open thread: a header, the conversation (each reply's steps folded), then the composer with the account
//! and model chips.
//! Messages follow Zed's agent panel: user turns in a card, agent text as markdown, tools as one-line rows.

use agent::thread::{ChatItem, ThreadState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::shell::tabs::tab_row;

use crate::{MiraiWindow, short_folder_name};

#[path = "thread_changes.rs"]
mod thread_changes;
#[path = "thread_edit_card.rs"]
mod thread_edit_card;
#[path = "thread_empty_state.rs"]
mod thread_empty_state;
#[path = "thread_snapshot_cache.rs"]
mod thread_snapshot_cache;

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
    /// Verb and object of the live row while the thread runs.
    pub live_step: (String, String),
}

/// All diff lines are copied only while the Changes view draws them; else the first file keeps a short preview.
fn changed_file_for_view(index: usize, change: &agent::changes::FileChange, all_lines: bool) -> agent::changes::FileChange {
    let lines = match (all_lines, index) {
        (true, _) => change.lines.clone(),
        (false, 0) => thread_edit_card::preview_lines(&change.lines),
        _ => Vec::new(),
    };
    agent::changes::FileChange { path: change.path.clone(), added: change.added, removed: change.removed, lines, from_disk: change.from_disk }
}

/// The tool call still running in the newest reply, else whether the agent thinks or works.
fn live_step(items: &[ChatItem]) -> (String, String) {
    let running_tool = items.iter().rev().take_while(|item| !matches!(item, ChatItem::User(_))).find_map(|item| match item {
        ChatItem::Tool { title, kind, status, .. } if !matches!(status.as_str(), "completed" | "failed") => Some(ui::live_tool_parts(title, kind)),
        _ => None,
    });
    running_tool.unwrap_or_else(|| {
        let verb = if matches!(items.last(), Some(ChatItem::Thought(_))) { "Thinking" } else { "Working" };
        (verb.to_string(), String::new())
    })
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
            changes: thread.changes.iter().enumerate().map(|(index, change)| changed_file_for_view(index, change, self.show_changes)).collect(),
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
            live_step: live_step(&thread.items),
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
    /// The thread tabs, the running workers, then history and ⋯.
    fn render_thread_header(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let workers = (thread.running_workers > 0).then(|| {
            div()
                .flex_none()
                .px_1()
                .text_color(cx.theme().muted_foreground)
                .child(format!("{} worker{}", thread.running_workers, if thread.running_workers == 1 { "" } else { "s" }))
        });
        tab_row(cx)
            .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
            .child(self.render_thread_tabs(cx))
            .children(workers)
            .child(self.render_new_thread_button(cx))
    }

    fn render_messages(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if thread.item_count == 0 {
            return self.render_empty_thread(thread.session_ready, cx).into_any_element();
        }
        let running = thread.state == ThreadState::Running;
        let row = |content: AnyElement| h_flex().w_full().justify_center().child(div().w_full().max_w(ui::synara::CHAT_MAX_WIDTH).px(px(18.)).py(px(6.)).child(content));
        let plan = (!thread.plan.is_empty()).then(|| row(ui::plan(&thread.plan, cx).into_any_element()));
        let working = thread.running_seconds.filter(|_| running).map(|seconds| row(ui::working_row(&thread.live_step.0, &thread.live_step.1, seconds, cx)));
        let edits = (!running && !thread.changes.is_empty()).then(|| row(self.render_edit_card(thread, cx)));
        v_flex().flex_1().min_h_0().child(self.messages.element(|this: &mut Self| &mut this.messages, cx)).children(plan).children(edits).children(working).into_any_element()
    }
}
