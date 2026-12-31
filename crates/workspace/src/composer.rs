//! The message box under a thread: the text, a control row (attach, access, voice, model, send or stop) and the
//! context strip on the frame. Typing `@` opens the list above the box.

use agent::thread::ThreadState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, v_flex};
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
#[path = "composer/keys.rs"]
mod keys;
#[path = "composer/mention_suggestions.rs"]
mod mention_suggestions;

use crate::composer_kit;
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
        let model_chip = match thread {
            Some(thread) => self.render_session_controls(thread, cx),
            None => vec![self.render_draft_model_chip(cx)],
        };
        // Access: the same four levels for every agent, and Plan first. Quota news shows only when there is any.
        let access = div().flex_none().child(self.render_access_pill(thread, cx));
        let quota = thread.and_then(|thread| self.render_quota_hint(&thread.id, cx));
        let commands = self.matching_commands(cx);
        let permission = thread.and_then(|thread| Some((thread.pending_permission.as_ref()?, mmwm::data::projects::project_name(&self.hub.read(), &thread.cwd))));
        let permission = permission.map(|(request, project)| thread_extras::render_permission(request, &project, Self::answer_permission, Self::allow_always, cx));
        // An agent's upload asks here, like a permission: a card, not a dialog.
        let upload_cards = thread.map(|thread| self.render_upload_cards(thread, cx)).unwrap_or_default();
        let has_text = !self.composer.read(cx).value().trim().is_empty();
        let routing_state = thread.map(|thread| (thread.id.clone(), thread.smart_routing));
        let send = composer_kit::send_button("send-or-stop", running, has_text, cx).on_click(cx.listener(move |this, _, window, cx| match (running, thread_id.clone()) {
            (true, Some(thread_id)) => {
                agent::sounds::play(agent::sounds::Sound::Cancelled);
                this.hub.send(HubCall::StopThread { thread_id })
            }
            _ => this.send_and_remember(window, cx),
        }));
        let context_ring = thread.and_then(|thread| match (thread.context_used, thread.context_window) {
            (Some(used), Some(window_tokens)) if used > 0 && window_tokens > 0 => Some(context_ring::context_ring(self.hub.clone(), thread.id.clone(), used, window_tokens, thread.can_compact, &theme)),
            _ => None,
        });
        let compact_offer = thread
            .filter(|thread| thread.can_compact && compact_banner::should_show(thread.context_used, thread.context_window, agent::context_prefs::compact_threshold_percent(), thread.state == ThreadState::Running))
            .map(|thread| compact_banner::banner(self.hub.clone(), thread.id.clone(), &theme, cx));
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
        let went_back = thread.and_then(|thread| self.render_went_back(&thread.id, cx));
        let paused_chains = thread.map(|thread| self.render_paused_chains(&thread.id, cx)).unwrap_or_default();
        let placeholder_hint = (!hint.is_empty()).then(|| div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(hint));
        div().w_full().px(px(10.)).pb(px(10.)).child(
            v_flex()
                .w_full()
                .max_w(ui::synara::CHAT_MAX_WIDTH)
                .mx_auto()
                .gap_1()
                .children(upload_cards)
                .children(permission)
                .children(went_back)
                .children(paused_chains)
                .children(compact_offer)
                .when(!commands.is_empty(), |column| column.child(thread_extras::render_commands(&commands, self.command_highlight, Self::set_composer_text, cx)))
                .when(commands.is_empty() && !self.file_suggestions.is_empty(), |column| column.child(self.render_file_suggestions(cx)))
                .children(queued)
                .child(composer_kit::composer_frame(
                    focused,
                    attachment_chips
                    .into_iter()
                    .chain([
                        crate::composer_paste::wrap(composer_kit::text_area(&self.composer), &self.composer, "thread-composer-drop").into_any_element(),
                        // Only the model chip and the notes give way when the panel is narrow, so Send stays on screen.
                        composer_kit::control_row(&self.composer_row_width)
                            .child(div().flex_none().child(self.render_plus_button(routing_state, cx)))
                            .child(access)
                            .child(div().flex_1().min_w_0().children(placeholder_hint))
                            .children(quota)
                            .children(token_counter::counter(token_count, self.composer_row_width.is_compact(), &theme))
                            .children(context_ring)
                            .children(crate::composer_mic::mic_button(&self.composer, &theme))
                            .children(model_chip)
                            .child(div().flex_none().child(send))
                            .into_any_element(),
                    ])
                    .collect(),
                    Some(self.render_context_strip(cx).into_any_element()),
                    cx,
                )),
        )
    }

    /// No thread yet: the same model chip and picker, for the account, model and thinking the new thread starts on.
    fn render_draft_model_chip(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        let on_pick: mmwm::OnDraftPick = std::rc::Rc::new(move |choice, cx| {
            let _ = view.update(cx, |this, cx| {
                this.draft_choice = choice;
                cx.notify();
            });
        });
        crate::session_chips::model_chip_for_draft("draft-model-picker", &self.hub, self.draft_choice.clone(), on_pick, self.composer_row_width.is_compact(), cx)
    }

    /// "+": routing, attachments and templates.
    fn render_plus_button(&self, routing_state: Option<(String, bool)>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let hub = self.hub.clone();
        let draft_routing_on = self.draft_routing.unwrap_or_else(agent::routing_prefs::smart_routing_enabled);
        let project_root = self.project_root.clone();
        let current_text = self.composer.read(cx).value().to_string();
        composer_kit::add_button("composer-plus", cx).dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, window, cx| {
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

    fn allow_always(&mut self, command: String) {
        if let Some(thread_id) = self.selected_thread.clone() {
            agent::sounds::play(agent::sounds::Sound::Confirm);
            self.hub.send(HubCall::AllowCommand { thread_id, command });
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

    pub(crate) fn set_composer_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| {
            composer.set_value(text, window, cx);
            composer.focus(window, cx);
        });
    }
}
