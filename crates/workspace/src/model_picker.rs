//! Composer model picker, three columns like Synara's: agent, account, model. Search covers only the
//! selected account's models. Picking another account moves the thread to it; nothing else is loaded.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use ui::kit::tokens::{ICON_12, radius_picker_panel};
use ui::synara::{self, PickerRow, Status};

use crate::chat_pickers::capitalized;
use crate::composer_kit;
use crate::session_chips::{model_label, short_account_name};

const AGENT_COLUMN_WIDTH: Pixels = px(168.);
const ACCOUNT_COLUMN_WIDTH: Pixels = px(208.);
const MODEL_COLUMN_WIDTH: Pixels = px(272.);
const PANEL_HEIGHT: Pixels = px(340.);

pub(crate) fn agent_label(provider: &str) -> String {
    match crate::accounts_view::provider_label(provider) {
        label if label == provider => capitalized(provider),
        label => label.to_string(),
    }
}

struct Account {
    id: String,
    name: String,
    provider: String,
    limited: bool,
    needs_sign_in: bool,
}

struct AgentGroup {
    provider: String,
    accounts: Vec<Account>,
}

struct ThreadModels {
    current_agent_id: String,
    current_provider: String,
    models: Vec<(String, String)>,
    notes: Vec<(String, String)>,
    model: Option<String>,
    has_session: bool,
    efforts: Vec<String>,
    effort: Option<String>,
    running: bool,
    session_error: Option<String>,
    needs_sign_in: bool,
}


/// The popover content's state: which agent and account are shown, and the search box.
pub(crate) struct ModelPicker {
    hub: HubHandle,
    thread_id: String,
    search: Entity<InputState>,
    agent_provider: Option<String>,
    account_id: Option<String>,
    warmed: bool,
    highlight: usize,
    keyboard_used: bool,
    shown_model_ids: Vec<String>,
    close_popover: Option<Box<dyn Fn(&mut Window, &mut App)>>,
}

/// Models whose id or name contains the lowercase `query`; all of them for an empty query.
fn matching_models<'a>(models: &'a [(String, String)], query: &str) -> Vec<&'a (String, String)> {
    models.iter().filter(|(id, name)| query.is_empty() || id.to_lowercase().contains(query) || name.to_lowercase().contains(query)).collect()
}

/// The thread's own account also needs sign-in when its session open failed for a login.
fn mark_current_sign_in(groups: &mut [AgentGroup], data: &ThreadModels) {
    if !data.needs_sign_in {
        return;
    }
    for account in groups.iter_mut().flat_map(|group| group.accounts.iter_mut()) {
        if account.id == data.current_agent_id {
            account.needs_sign_in = true;
        }
    }
}

fn account_status(account: &Account) -> (Status, &'static str) {
    if account.needs_sign_in {
        (Status::SignIn, "Sign in needed")
    } else if account.limited {
        (Status::Limited, "Limited")
    } else {
        (Status::Ready, "")
    }
}

fn next_highlight(key: &str, highlight: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match key {
        "down" => Some((highlight + 1) % count),
        "up" => Some((highlight + count - 1) % count),
        _ => None,
    }
}

/// A pill that opens the picker for this thread. The pill is the trigger.
pub(crate) fn model_picker_popover(id: &'static str, trigger: gpui_kit::component::button::Button, hub: HubHandle, thread_id: String) -> Popover {
    Popover::new(id)
        .anchor(Anchor::BottomLeft)
        .trigger(trigger)
        .p_0()
        .overflow_hidden()
        .content(move |popover, window, cx| {
            let picker = window.use_keyed_state(SharedString::from(format!("{id}-state")), cx, |window, cx| ModelPicker::new(hub.clone(), thread_id.clone(), window, cx));
            let popover_handle = cx.entity().downgrade();
            let _ = popover;
            picker.update(cx, |picker, _| {
                picker.follow_thread(&thread_id);
                picker.close_popover = Some(Box::new(move |window, cx| {
                    let _ = popover_handle.update(cx, |popover, cx| popover.dismiss(window, cx));
                }));
            });
            picker
        })
}

impl ModelPicker {
    fn new(hub: HubHandle, thread_id: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search models"));
        search.update(cx, |search, cx| search.focus(window, cx));
        Self { hub, thread_id, search, agent_provider: None, account_id: None, warmed: false, highlight: 0, keyboard_used: false, shown_model_ids: Vec::new(), close_popover: None }
    }

    fn follow_thread(&mut self, thread_id: &str) {
        if self.thread_id != thread_id {
            self.thread_id = thread_id.to_string();
            self.agent_provider = None;
            self.account_id = None;
            self.warmed = false;
            self.highlight = 0;
            self.keyboard_used = false;
        }
    }

    fn close(&self, window: &mut Window, cx: &mut App) {
        if let Some(close) = &self.close_popover {
            close(window, cx);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if let Some(highlight) = next_highlight(key, self.highlight, self.shown_model_ids.len()) {
            self.highlight = highlight;
            self.keyboard_used = true;
        } else if key == "enter" {
            let Some(model) = self.shown_model_ids.get(self.highlight).cloned() else { return };
            self.pick_model(model);
            self.close(window, cx);
        } else if key == "escape" {
            self.close(window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn groups(&self) -> Vec<AgentGroup> {
        let hub = self.hub.read();
        let mut groups: Vec<AgentGroup> = Vec::new();
        for slot in hub.pool.all_agents().iter() {
            let account = Account {
                id: slot.spec.id.clone(),
                name: short_account_name(&slot.spec.display_name),
                provider: slot.spec.provider.clone(),
                limited: slot.status.lock().map(|status| status.limit.is_some()).unwrap_or(false),
                needs_sign_in: crate::sign_in_needed::slot_needs_sign_in(slot),
            };
            match groups.iter_mut().find(|group| group.provider == account.provider) {
                Some(group) => group.accounts.push(account),
                None => groups.push(AgentGroup { provider: account.provider.clone(), accounts: vec![account] }),
            }
        }
        groups
    }

    fn thread_models(&self) -> Option<ThreadModels> {
        let hub = self.hub.read();
        let thread = hub.thread(&self.thread_id)?;
        let slot = hub.pool.agent(thread.agent_index);
        let spec = &slot.spec;
        Some(ThreadModels {
            needs_sign_in: crate::sign_in_needed::thread_needs_sign_in(thread, &slot),
            current_agent_id: spec.id.clone(),
            current_provider: spec.provider.clone(),
            models: thread.models.clone(),
            notes: thread.model_notes.clone(),
            model: thread.model.clone().or_else(|| thread.wanted_model.clone()),
            has_session: thread.session_id.is_some(),
            efforts: thread.efforts.clone(),
            effort: thread.effort.clone(),
            running: thread.state == agent::thread::ThreadState::Running,
            session_error: thread.session_error.clone().filter(|_| !thread.session_opening),
        })
    }


    fn render_agent_column(&self, groups: &[AgentGroup], active_provider: &str, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut column = v_flex().id("picker-agents").w(AGENT_COLUMN_WIDTH).flex_none().h_full().min_h_0().p_1().gap_px().overflow_y_scrollbar().child(synara::column_heading("Agent", cx));
        for group in groups {
            let ready = group.accounts.iter().filter(|account| !account.limited && !account.needs_sign_in).count();
            let provider = group.provider.clone();
            let row = PickerRow::new(format!("picker-agent-{}", group.provider), agent_label(&group.provider))
                .leading(composer_kit::provider_mark(&group.provider, &theme))
                .hint(format!("{ready}/{}", group.accounts.len()))
                .selected(group.provider == active_provider)
                .render(window, cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.agent_provider = Some(provider.clone());
                    this.account_id = None;
                    cx.notify();
                }));
            column = column.child(row);
        }
        column
    }

    fn render_account_column(&self, group: Option<&AgentGroup>, active_account: &str, move_on_click: bool, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut column = v_flex()
            .id("picker-accounts")
            .w(ACCOUNT_COLUMN_WIDTH)
            .flex_none()
            .h_full()
            .min_h_0()
            .p_1()
            .gap_px()
            .overflow_y_scrollbar()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(synara::column_heading("Account", cx));
        for account in group.map(|group| group.accounts.as_slice()).unwrap_or_default() {
            let (account_id, thread_id, hub) = (account.id.clone(), self.thread_id.clone(), self.hub.clone());
            let (status, hint) = account_status(account);
            let row = PickerRow::new(format!("picker-account-{}", account.id), account.name.clone())
                .status(status)
                .hint(hint)
                .dimmed(account.limited || account.needs_sign_in)
                .selected(account.id == active_account)
                .render(window, cx)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.account_id = Some(account_id.clone());
                    this.warmed = false;
                    this.highlight = 0;
                    this.keyboard_used = false;
                    this.search.update(cx, |search, cx| search.set_value("", window, cx));
                    if move_on_click {
                        hub.send(HubCall::ThreadMove { thread_id: thread_id.clone(), agent_id: account_id.clone() });
                    }
                    cx.notify();
                }));
            column = column.child(row);
        }
        column
    }

    fn picker_note(text: &'static str, cx: &mut Context<Self>) -> Div {
        div().px_2().py_1p5().text_size(synara::ui_xs_size(cx)).text_color(cx.theme().muted_foreground).child(text)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_model_rows(&mut self, models: &[(String, String)], notes: &[(String, String)], provider: &str, current_model: Option<&String>, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let hover_fill = cx.theme().list_hover;
        let shown = matching_models(models, query);
        self.highlight = self.highlight.min(shown.len().saturating_sub(1));
        self.shown_model_ids = shown.iter().map(|(id, _)| id.clone()).collect();
        let mut rows = Vec::new();
        if shown.is_empty() {
            rows.push(Self::picker_note("No models match.", cx).into_any_element());
        }
        for (position, (model_id, name)) in shown.into_iter().enumerate() {
            let highlighted = position == self.highlight && (!query.is_empty() || self.keyboard_used);
            let is_current = current_model == Some(model_id);
            let note = notes.iter().find(|(note_id, _)| note_id == model_id).map(|(_, note)| note.clone()).filter(|note| !note.is_empty());
            let picked = model_id.clone();
            let mut row = PickerRow::new(format!("picker-model-{model_id}"), model_label(provider, model_id, name)).selected(is_current);
            if let Some(note) = note {
                row = row.subtitle(note);
            }
            rows.push(
                row.render(window, cx)
                    .when(highlighted && !is_current, |row| row.bg(hover_fill))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick_model(picked.clone());
                        cx.stop_propagation();
                        this.close(window, cx);
                    }))
                    .into_any_element(),
            );
        }
        rows
    }

    /// Shown instead of an endless "Loading models…" when the account could not open a session.
    fn render_open_failure(&self, error: String, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (hub, thread_id) = (self.hub.clone(), self.thread_id.clone());
        let message = div().px_2().py_1p5().text_size(synara::ui_xs_size(cx)).text_color(cx.theme().danger).child(format!("Could not load models: {error}"));
        let retry = PickerRow::new("picker-retry", "Try again").render(window, cx).on_click(move |_, _, _| hub.send(HubCall::ThreadWarm { thread_id: thread_id.clone() }));
        v_flex().child(message).child(retry)
    }

    /// The account is not logged in: say so (muted) and offer its login.
    fn render_sign_in_needed(&self, agent_id: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (hub, sign_in_id) = (self.hub.clone(), agent_id.to_string());
        let note = Self::picker_note("Sign in needed. Log in to this account, then restart it in Accounts.", cx);
        let sign_in = PickerRow::new("picker-sign-in", "Sign in").render(window, cx).on_click(cx.listener(move |this, _, window, cx| {
            crate::sign_in_needed::start_sign_in(&sign_in_id, &hub, window, cx);
            this.close(window, cx);
        }));
        v_flex().child(note).child(sign_in)
    }

    fn pick_model(&self, model: String) {
        agent::sounds::play(agent::sounds::Sound::Select);
        self.hub.send(HubCall::ThreadSetModel { thread_id: self.thread_id.clone(), model });
    }

    fn render_model_column(&mut self, data: &ThreadModels, account_is_current: bool, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let query = self.search.read(cx).value().trim().to_lowercase();
        let mut list = v_flex().id("picker-models").flex_1().min_h_0().p_1().gap_px().overflow_y_scrollbar();
        if !account_is_current {
            self.shown_model_ids.clear();
            let note = if data.running { "This thread is running. Stop it to switch accounts." } else { "Click the account to load its models." };
            list = list.child(Self::picker_note(note, cx));
        } else if data.needs_sign_in {
            self.shown_model_ids.clear();
            list = list.child(self.render_sign_in_needed(&data.current_agent_id, window, cx));
        } else if let Some(error) = data.session_error.clone().filter(|_| data.models.is_empty() && !data.has_session) {
            list = list.child(self.render_open_failure(error, window, cx));
        } else if data.models.is_empty() && !data.has_session {
            if !self.warmed {
                self.warmed = true;
                self.hub.send(HubCall::ThreadWarm { thread_id: self.thread_id.clone() });
            }
            list = list.child(Self::picker_note("Loading models…", cx));
            for index in 0..4 {
                list = list.child(synara::skeleton_row(index, cx));
            }
        } else if data.models.is_empty() {
            let name = data.model.clone().unwrap_or_else(|| "default".into());
            list = list.child(PickerRow::new("picker-model-default", name).selected(true).render(window, cx));
            list = list.child(Self::picker_note("This agent offers no other models.", cx));
        } else {
            let rows = self.render_model_rows(&data.models, &data.notes, &data.current_provider, data.model.as_ref(), &query, window, cx);
            list = list.children(rows);
        }
        let search_box = div().p_1().border_b_1().border_color(theme.border).child(Input::new(&self.search).prefix(ui::mirai_icon("search").size(ICON_12)));
        v_flex().w(MODEL_COLUMN_WIDTH).flex_none().h_full().min_h_0().border_l_1().border_color(theme.border).child(search_box).child(list)
    }

    /// Thinking effort as a dropdown: the current level on the button, every level in the menu.
    fn render_effort_row(&self, data: &ThreadModels, cx: &mut Context<Self>) -> Option<Div> {
        if data.efforts.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let label = data.effort.as_deref().map(capitalized).unwrap_or_else(|| "Default".into());
        let (hub, thread_id, efforts, current) = (self.hub.clone(), self.thread_id.clone(), data.efforts.clone(), data.effort.clone());
        let effort_menu = gpui_kit::component::button::Button::new("picker-effort").ghost().label(label).dropdown_caret(true).dropdown_menu_with_anchor(Anchor::BottomRight, move |mut menu, _, _| {
            for level in &efforts {
                let (hub, thread_id, picked) = (hub.clone(), thread_id.clone(), level.clone());
                menu = menu.item(PopupMenuItem::new(capitalized(level)).checked(current.as_ref() == Some(level)).on_click(move |_, _, _| hub.send(HubCall::ThreadSetEffort { thread_id: thread_id.clone(), effort: picked.clone() })));
            }
            menu
        });
        Some(
            h_flex()
                .w_full()
                .px_3()
                .h(px(32.))
                .gap_3()
                .items_center()
                .border_t_1()
                .border_color(theme.border)
                .text_size(synara::ui_size(cx))
                .child(div().flex_1().child("Thinking"))
                .child(effort_menu),
        )
    }
}

impl Render for ModelPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(data) = self.thread_models() else {
            return div().p_3().text_size(synara::ui_size(cx)).child("No thread open.").into_any_element();
        };
        let mut groups = self.groups();
        mark_current_sign_in(&mut groups, &data);
        let active_provider = self.agent_provider.clone().unwrap_or_else(|| data.current_provider.clone());
        let active_group = groups.iter().find(|group| group.provider == active_provider);
        let active_account = match (&self.account_id, active_group) {
            (Some(id), Some(group)) if group.accounts.iter().any(|account| &account.id == id) => id.clone(),
            (_, Some(group)) if group.accounts.iter().any(|account| account.id == data.current_agent_id) => data.current_agent_id.clone(),
            (_, Some(group)) => group.accounts.first().map(|account| account.id.clone()).unwrap_or_default(),
            _ => String::new(),
        };
        let account_is_current = active_account == data.current_agent_id;
        let move_on_click = !data.running;
        let effort_row = if account_is_current { self.render_effort_row(&data, cx) } else { None };
        let columns = h_flex()
            .h(PANEL_HEIGHT)
            .items_start()
            .child(self.render_agent_column(&groups, &active_provider, window, cx))
            .child(self.render_account_column(active_group, &active_account, move_on_click, window, cx))
            .child(self.render_model_column(&data, account_is_current, window, cx));
        v_flex().rounded(radius_picker_panel()).overflow_hidden().on_key_down(cx.listener(Self::on_key_down)).child(columns).children(effort_row).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn models() -> Vec<(String, String)> {
        vec![("gpt-5".into(), "GPT 5".into()), ("claude-opus".into(), "Opus".into())]
    }

    #[::core::prelude::v1::test]
    fn empty_query_shows_all_models() {
        assert_eq!(matching_models(&models(), "").len(), 2);
    }

    #[::core::prelude::v1::test]
    fn query_matches_id_or_name_ignoring_case() {
        let list = models();
        assert_eq!(matching_models(&list, "opus").len(), 1);
        assert_eq!(matching_models(&list, "gpt 5").len(), 1);
        assert!(matching_models(&list, "zzz").is_empty());
    }

    #[::core::prelude::v1::test]
    fn highlight_wraps_both_ways() {
        assert_eq!(next_highlight("down", 2, 3), Some(0));
        assert_eq!(next_highlight("up", 0, 3), Some(2));
        assert_eq!(next_highlight("down", 0, 0), None);
        assert_eq!(next_highlight("a", 0, 3), None);
    }
}
