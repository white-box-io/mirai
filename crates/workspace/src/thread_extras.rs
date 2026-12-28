//! What every chat composer shares: the permission prompt and the slash commands popup.
//! The leader chat and the normal thread view both draw these.

use agent::acp::PermissionRequest;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use mmwm::data::needs_you::{AnswerChoice, answer_options};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use ui::kit::menu::popover_surface;

use crate::fuzzy;

pub(crate) const MAX_COMMANDS_SHOWN: usize = 8;

/// Picks a command in the popup: gets the text to put in the message box.
pub(crate) type ChooseCommand<V> = fn(&mut V, String, &mut Window, &mut Context<V>);

/// Answers a permission request: request id, chosen option (None = cancel).
pub(crate) type AnswerPermission<V> = fn(&mut V, u64, Option<String>);

/// Allows a command for the whole project, for every agent; the waiting prompt is then answered by the hub.
pub(crate) type AllowAlways<V> = fn(&mut V, String);

/// The word after `/` while the box holds only that word.
pub(crate) fn typed_command_query(text: &str) -> Option<String> {
    let query = text.strip_prefix('/')?;
    (!query.contains(char::is_whitespace)).then(|| query.to_string())
}

/// Commands matching what follows `/`, best first: the agent's own, then `extra_commands`.
pub(crate) fn matching_commands(hub: &HubHandle, thread_id: Option<&str>, text: &str, extra_commands: &[(&str, &str)]) -> Vec<(String, String)> {
    let Some(query) = typed_command_query(text) else { return Vec::new() };
    let agent_commands = {
        let hub = hub.read();
        thread_id.and_then(|thread_id| hub.thread(thread_id)).map(|thread| thread.commands.clone()).unwrap_or_default()
    };
    let all = agent_commands.into_iter().map(|command| (command.name, command.description)).chain(extra_commands.iter().map(|(name, description)| (name.to_string(), description.to_string())));
    if query.is_empty() {
        return all.take(MAX_COMMANDS_SHOWN).collect();
    }
    let mut scored: Vec<(i32, (String, String))> = all.filter_map(|command| Some((fuzzy::fuzzy_match(&command.0, &query)?.score, command))).collect();
    scored.sort_by(|first, second| second.0.cmp(&first.0));
    scored.into_iter().take(MAX_COMMANDS_SHOWN).map(|(_, command)| command).collect()
}

/// The highlighted row after an arrow key; None for any other key.
pub(crate) fn highlight_after_key(key: &str, highlight: usize, count: usize) -> Option<usize> {
    match key {
        "down" => Some((highlight + 1) % count),
        "up" => Some((highlight + count - 1) % count),
        _ => None,
    }
}

/// The text Enter or Tab puts in the box when the highlighted command is not typed in full yet.
pub(crate) fn completion_text(commands: &[(String, String)], highlight: usize, text: &str) -> Option<String> {
    let (name, _) = commands.get(highlight.min(commands.len().saturating_sub(1)))?;
    let typed = typed_command_query(text).unwrap_or_default();
    (typed != *name).then(|| format!("/{name} "))
}

pub(crate) fn render_commands<V: 'static>(commands: &[(String, String)], highlight: usize, choose: ChooseCommand<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
    let theme = cx.theme().clone();
    let palette = ::theme::palette(cx);
    let highlight = highlight.min(commands.len().saturating_sub(1));
    let mut list = popover_surface(cx).w_full().p(px(6.));
    for (position, (name, description)) in commands.iter().enumerate() {
        let text = format!("/{name} ");
        list = list.child(
            h_flex()
                .id(SharedString::from(format!("slash-command-{name}")))
                .h(px(30.))
                .flex_none()
                .px(px(10.))
                .gap_2()
                .items_center()
                .rounded(ui::kit::tokens::radius_lg())
                .cursor_pointer()
                .when(position == highlight, |row| row.bg(palette.menu_selected))
                .hover(move |style| style.bg(palette.menu_hover))
                .child(div().flex_none().text_size(ui::kit::tokens::text_ui(cx)).font_family(theme.mono_font_family.clone()).child(format!("/{name}")))
                .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(description.clone()))
                .on_click(cx.listener(move |this, _, window, cx| choose(this, text.clone(), window, cx))),
        );
    }
    list
}

fn rejects(request: &PermissionRequest, option_id: &str) -> bool {
    request.options.iter().any(|option| option.option_id == option_id && option.kind.as_deref().is_some_and(|kind| kind.starts_with("reject")))
}

/// The agent's options with Mirai's own "Always allow", the same as work mode (`mmwm::data::needs_you`).
pub(crate) fn render_permission<V: 'static>(request: &PermissionRequest, project: &str, answer: AnswerPermission<V>, allow_always: AllowAlways<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
    let theme = cx.theme().clone();
    let request_id = request.request_id;
    let mut buttons = h_flex().gap_1().flex_wrap().justify_end();
    let mut has_primary = false;
    for (index, option) in answer_options(request, project).into_iter().enumerate() {
        let button = Button::new(("permission-answer", index)).label(option.label).when(!option.note.is_empty(), |button| button.tooltip(option.note));
        let button = match option.choice {
            AnswerChoice::Option { option_id, .. } if rejects(request, &option_id) => button.outline().on_click(cx.listener(move |this, _, _, _| answer(this, request_id, Some(option_id.clone())))),
            AnswerChoice::Option { option_id, .. } => {
                let button = if has_primary { button.outline() } else { button.primary() };
                has_primary = true;
                button.on_click(cx.listener(move |this, _, _, _| answer(this, request_id, Some(option_id.clone()))))
            }
            AnswerChoice::AlwaysAllow { rule } => button.outline().on_click(cx.listener(move |this, _, _, _| allow_always(this, rule.clone()))),
            AnswerChoice::ApprovePlan => continue,
        };
        buttons = buttons.child(button);
    }
    buttons = buttons.child(Button::new("permission-cancel").ghost().label("Cancel").on_click(cx.listener(move |this, _, _, _| answer(this, request_id, None))));
    ui::chat_card(cx)
        .p(px(10.))
        .gap_2()
        .child(h_flex().gap_1p5().items_center().text_size(ui::kit::tokens::text_ui(cx)).child(ui::mirai_icon("warning").small().text_color(theme.warning)).child(div().min_w_0().child(request.title.clone())))
        .when_some(request.description.clone(), |card, description| card.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(description)))
        .child(buttons)
}

pub(crate) fn send_permission_answer(hub: &HubHandle, thread_id: Option<String>, request_id: u64, option_id: Option<String>) {
    if let Some(thread_id) = thread_id {
        hub.send(HubCall::PermissionAnswer { thread_id, request_id, option_id });
    }
}
