//! The model picker of both windows: agents on the left, the shown agent's accounts on top, its models below and
//! the thinking level at the foot. Everything works from the keyboard while the search has the focus.

mod agents;
mod data;
mod models;
mod thinking;

use std::time::Duration;

use agent::sounds::{Sound, play};
use gpui_kit::component::input::{IndentInline, Input, InputState, MoveLeft, MoveRight};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use ui::kit::menu::picker_surface;

use crate::chat_pickers::capitalized;
use data::{ThreadModels, agent_groups, draft_models, mark_current_sign_in, shown_account, thread_models};
use mmwm::OnDraftPick;
use mmwm::data::draft_choice::DraftChoice;

/// What the picker changes: an open thread, or the choice a new thread will start on.
#[derive(Clone)]
pub(crate) enum Target {
    Thread(String),
    Draft { choice: DraftChoice, on_pick: OnDraftPick },
}

impl Target {
    fn same_kind(&self, other: &Target) -> bool {
        match (self, other) {
            (Target::Thread(left), Target::Thread(right)) => left == right,
            (Target::Draft { .. }, Target::Draft { .. }) => true,
            _ => false,
        }
    }
}

const PICKER_WIDTH: f32 = 600.;
const LISTS_HEIGHT: f32 = 268.;
const LISTS_MIN_HEIGHT: f32 = 96.;
/// The search, thinking and key rows, plus the message box under the picker.
const HEIGHT_AROUND_LISTS: f32 = 300.;
const WINDOW_MARGIN: f32 = 16.;
const HUB_READ_GAP: Duration = Duration::from_millis(150);

pub(crate) fn agent_label(provider: &str) -> String {
    match crate::accounts_view::provider_label(provider) {
        label if label == provider => capitalized(provider),
        label => label.to_string(),
    }
}

/// The popover content's state: which agent and account are shown, and the search box.
pub(crate) struct ModelPicker {
    hub: HubHandle,
    target: Target,
    search: Entity<InputState>,
    agent_provider: Option<String>,
    account_id: Option<String>,
    warmed: bool,
    highlight: usize,
    keyboard_used: bool,
    shown_model_ids: Vec<String>,
    scroll: ScrollHandle,
    close_popover: Option<Box<dyn Fn(&mut Window, &mut App)>>,
    /// New team rows: a "Best free" row above the agents picks no account at all.
    best_free: bool,
    _hub_watch: Task<()>,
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

/// 0 for "1" up to 8 for "9".
fn model_for_key(key: &str) -> Option<usize> {
    let number: usize = key.parse().ok()?;
    (1..=9).contains(&number).then(|| number - 1)
}

/// The level beside `current`, stopping at both ends; the lowest when none is set.
fn stepped_level(current: Option<usize>, count: usize, up: bool) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match (current, up) {
        (None, _) => 0,
        (Some(current), true) => (current + 1).min(last),
        (Some(current), false) => current.saturating_sub(1),
    })
}

/// The design's width and list height, smaller when the window is.
fn picker_size(window_width: f32, window_height: f32) -> (f32, f32) {
    let width = PICKER_WIDTH.min(window_width - WINDOW_MARGIN);
    let lists_height = (window_height - HEIGHT_AROUND_LISTS).clamp(LISTS_MIN_HEIGHT, LISTS_HEIGHT);
    (width, lists_height)
}

/// A pill that opens the picker for this thread, or for a new thread's choice. The pill is the trigger.
pub(crate) fn model_picker_popover(id: &'static str, trigger: gpui_kit::component::button::Button, hub: HubHandle, target: Target) -> Popover {
    picker_popover(id.into(), trigger, hub, target, false)
}

/// The same picker for a New team role: a "Best free" row on top, and the id can be built at run time.
pub(crate) fn team_role_picker_popover(id: SharedString, trigger: gpui_kit::component::button::Button, hub: HubHandle, choice: DraftChoice, on_pick: OnDraftPick) -> Popover {
    picker_popover(id, trigger, hub, Target::Draft { choice, on_pick }, true)
}

fn picker_popover(id: SharedString, trigger: gpui_kit::component::button::Button, hub: HubHandle, target: Target, best_free: bool) -> Popover {
    Popover::new(id.clone())
        .anchor(Anchor::BottomRight)
        .offset(px(8.))
        .appearance(false)
        .trigger(trigger)
        .content(move |_, window, cx| {
            let picker = window.use_keyed_state(SharedString::from(format!("{id}-state")), cx, |window, cx| ModelPicker::new(hub.clone(), target.clone(), window, cx));
            let popover_handle = cx.entity().downgrade();
            picker.update(cx, |picker, _| {
                picker.best_free = best_free;
                picker.follow_target(&target);
                picker.close_popover = Some(Box::new(move |window, cx| {
                    let _ = popover_handle.update(cx, |popover, cx| popover.dismiss(window, cx));
                }));
            });
            picker
        })
}

/// Models load and accounts change while the picker is open.
fn watch_hub(hub: HubHandle, cx: &mut Context<ModelPicker>) -> Task<()> {
    let mut changes = hub;
    cx.spawn(async move |this, cx| {
        while changes.changed().await {
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
            cx.background_executor().timer(HUB_READ_GAP).await;
        }
    })
}

impl ModelPicker {
    fn new(hub: HubHandle, target: Target, window: &mut Window, cx: &mut Context<Self>) -> Self {
        play(Sound::MenuOpen);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search models"));
        search.update(cx, |search, cx| search.focus(window, cx));
        let watch = watch_hub(hub.clone(), cx);
        Self {
            hub,
            target,
            search,
            agent_provider: None,
            account_id: None,
            warmed: false,
            highlight: 0,
            keyboard_used: false,
            shown_model_ids: Vec::new(),
            scroll: ScrollHandle::new(),
            close_popover: None,
            best_free: false,
            _hub_watch: watch,
        }
    }

    /// Another thread starts over; a draft keeps what is shown and takes the newest choice.
    fn follow_target(&mut self, target: &Target) {
        if !self.target.same_kind(target) {
            self.agent_provider = None;
            self.account_id = None;
            self.warmed = false;
            self.highlight = 0;
            self.keyboard_used = false;
        }
        self.target = target.clone();
    }

    fn data(&self) -> Option<ThreadModels> {
        match &self.target {
            Target::Thread(thread_id) => thread_models(&self.hub, thread_id),
            Target::Draft { choice, .. } => Some(draft_models(&self.hub, choice)),
        }
    }

    fn thread_id(&self) -> Option<&str> {
        match &self.target {
            Target::Thread(thread_id) => Some(thread_id),
            Target::Draft { .. } => None,
        }
    }

    /// A draft is changed here at once, so the picker shows the pick before the window draws again.
    fn change_draft(&mut self, change: impl FnOnce(&DraftChoice) -> DraftChoice, cx: &mut App) {
        let Target::Draft { choice, on_pick } = &mut self.target else { return };
        *choice = change(choice);
        on_pick(choice.clone(), cx);
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_lowercase()
    }

    fn close(&self, window: &mut Window, cx: &mut App) {
        if let Some(close) = &self.close_popover {
            close(window, cx);
        }
    }

    fn pick_model(&mut self, model: String, cx: &mut App) {
        play(Sound::Select);
        match self.thread_id().map(String::from) {
            Some(thread_id) => self.hub.send(HubCall::ThreadSetModel { thread_id, model }),
            None => self.change_draft(|choice| choice.with_model(model), cx),
        }
    }

    fn pick_effort(&mut self, effort: String, cx: &mut App) {
        play(Sound::Toggle);
        match self.thread_id().map(String::from) {
            Some(thread_id) => self.hub.send(HubCall::ThreadSetEffort { thread_id, effort }),
            None => self.change_draft(|choice| choice.with_effort(effort), cx),
        }
    }

    fn show_account(&mut self, account_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.account_id = Some(account_id);
        self.warmed = false;
        self.highlight = 0;
        self.keyboard_used = false;
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        cx.notify();
    }

    /// Puts the thread (or the new thread's choice) on the account; its models load next.
    fn move_to_account(&mut self, account_id: String, cx: &mut App) {
        match self.thread_id().map(String::from) {
            Some(thread_id) => self.hub.send(HubCall::ThreadMove { thread_id, agent_id: account_id }),
            None => self.change_draft(|choice| choice.on_account(account_id), cx),
        }
    }

    /// Tab: shows the next account without moving the thread yet; Enter uses it.
    fn show_next_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.data() else { return };
        let provider = self.agent_provider.clone().unwrap_or_else(|| data.current_provider.clone());
        let groups = agent_groups(&self.hub);
        let Some(group) = groups.iter().find(|group| group.provider == provider) else { return };
        let shown = shown_account(Some(group), self.account_id.as_ref(), &data.current_agent_id);
        let current = group.accounts.iter().position(|account| account.id == shown).unwrap_or(0);
        if let Some(next) = group.accounts.get((current + 1) % group.accounts.len().max(1)) {
            play(Sound::TabSwitch);
            self.show_account(next.id.clone(), window, cx);
        }
    }

    /// Left and Right change the thinking level while nothing is typed; else they move the caret.
    fn step_effort(&mut self, up: bool, cx: &mut Context<Self>) {
        if !self.query(cx).is_empty() {
            return;
        }
        let Some(data) = self.data() else { return };
        let current = data.effort_index();
        if let Some(level) = stepped_level(current, data.efforts.len(), up).filter(|level| Some(*level) != current) {
            self.pick_effort(data.efforts[level].clone(), cx);
        }
        cx.stop_propagation();
    }

    /// Enter: the highlighted model, else the account Tab stopped on.
    fn use_highlighted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(model) = self.shown_model_ids.get(self.highlight).cloned() {
            if self.keyboard_used || !self.query(cx).is_empty() {
                self.pick_model(model, cx);
            }
            self.close(window, cx);
            return;
        }
        let Some(data) = self.data() else { return };
        if let Some(account_id) = self.account_id.clone().filter(|account_id| !data.running && *account_id != data.current_agent_id) {
            self.move_to_account(account_id, cx);
        }
    }

    /// A number picks a model while nothing is typed; caught before it reaches the search box.
    fn on_number_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.shift || !self.query(cx).is_empty() {
            return;
        }
        let model = model_for_key(&event.keystroke.key).and_then(|index| self.shown_model_ids.get(index)).cloned();
        if let Some(model) = model {
            self.pick_model(model, cx);
            self.close(window, cx);
            cx.stop_propagation();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if let Some(highlight) = next_highlight(key, self.highlight, self.shown_model_ids.len()) {
            self.highlight = highlight;
            self.keyboard_used = true;
            self.scroll.scroll_to_item(highlight);
        } else if key == "enter" {
            self.use_highlighted(window, cx);
        } else if key == "escape" {
            self.close(window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_search(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let palette = ::theme::palette(cx);
        h_flex()
            .h(px(46.))
            .flex_none()
            .px(px(16.))
            .gap(px(10.))
            .items_center()
            .text_size(px(14.))
            .border_b_1()
            .border_color(palette.menu_line)
            .child(ui::mirai_icon("search").text_color(palette.text_muted))
            .child(div().flex_1().min_w_0().child(Input::new(&self.search).appearance(false).text_size(px(14.))))
            .child(div().flex_none().font_family(theme.mono_font_family.clone()).font_weight(FontWeight::MEDIUM).text_size(px(11.5)).text_color(palette.text_muted).child("Esc"))
    }

    fn render_key_hints(&self, has_thinking: bool, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let palette = ::theme::palette(cx);
        let hint = |keys: &'static str, does: &'static str| {
            h_flex().flex_none().gap(px(8.)).child(div().font_weight(FontWeight::MEDIUM).text_color(palette.text_soft).child(keys)).child(div().text_color(palette.text_muted).child(does))
        };
        h_flex()
            .h(px(34.))
            .flex_none()
            .px(px(16.))
            .gap(px(18.))
            .items_center()
            .overflow_hidden()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(11.5))
            .border_t_1()
            .border_color(palette.menu_line)
            .child(hint("1 to 9", "model"))
            .child(hint("Tab", "account"))
            .children(has_thinking.then(|| hint("Left, Right", "thinking")))
            .child(div().flex_1())
            .child(hint("Enter", "use"))
    }
}

impl Render for ModelPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(data) = self.data() else {
            return picker_surface(cx).p(px(16.)).child("No thread open.").into_any_element();
        };
        let viewport = window.viewport_size();
        let (width, lists_height) = picker_size(f32::from(viewport.width), f32::from(viewport.height));
        let mut groups = agent_groups(&self.hub);
        mark_current_sign_in(&mut groups, &data);
        let provider = self.agent_provider.clone().unwrap_or_else(|| data.current_provider.clone());
        let group = groups.iter().find(|group| group.provider == provider);
        let account = shown_account(group, self.account_id.as_ref(), &data.current_agent_id);
        let thinking = if account == data.current_agent_id { self.render_thinking(&data, cx) } else { None };
        let has_thinking = thinking.is_some();
        let right = v_flex().flex_1().min_w_0().h_full().child(self.render_accounts(group, &account, data.running, cx)).child(self.render_models(&data, &account, cx));
        let lists = h_flex().w_full().h(px(lists_height)).items_stretch().child(self.render_agents(&groups, &provider, cx)).child(right);
        picker_surface(cx)
            .w(px(width))
            .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
            .capture_key_down(cx.listener(Self::on_number_key))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                cx.stop_propagation();
                this.show_next_account(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveLeft, _, cx| this.step_effort(false, cx)))
            .capture_action(cx.listener(|this, _: &MoveRight, _, cx| this.step_effort(true, cx)))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(self.render_search(cx))
            .child(lists)
            .children(thinking)
            .child(self.render_key_hints(has_thinking, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn highlight_wraps_both_ways() {
        assert_eq!(next_highlight("down", 2, 3), Some(0));
        assert_eq!(next_highlight("up", 0, 3), Some(2));
        assert_eq!(next_highlight("down", 0, 0), None);
        assert_eq!(next_highlight("a", 0, 3), None);
    }

    #[::core::prelude::v1::test]
    fn the_picker_shrinks_with_the_window() {
        assert_eq!(picker_size(1600., 900.), (600., 268.));
        assert_eq!(picker_size(500., 450.), (484., 150.));
        assert_eq!(picker_size(500., 200.).1, 96.);
    }

    #[::core::prelude::v1::test]
    fn number_keys_and_thinking_steps() {
        assert_eq!(model_for_key("1"), Some(0));
        assert_eq!(model_for_key("0"), None);
        assert_eq!(stepped_level(Some(2), 3, true), Some(2));
        assert_eq!(stepped_level(Some(0), 3, false), Some(0));
        assert_eq!(stepped_level(None, 3, true), Some(0));
        assert_eq!(stepped_level(None, 0, true), None);
    }
}
