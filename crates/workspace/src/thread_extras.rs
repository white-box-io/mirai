//! What every chat composer shares: the permission prompt, the slash commands popup and the mode pill.
//! The leader chat and the normal thread view both draw these.

use agent::acp::{PermissionRequest, SessionMode};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle};

use crate::fuzzy;

pub(crate) const MAX_COMMANDS_SHOWN: usize = 8;

/// Picks a command in the popup: gets the text to put in the message box.
pub(crate) type ChooseCommand<V> = fn(&mut V, String, &mut Window, &mut Context<V>);

/// Answers a permission request: request id, chosen option (None = cancel).
pub(crate) type AnswerPermission<V> = fn(&mut V, u64, Option<String>);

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
    let highlight = highlight.min(commands.len().saturating_sub(1));
    let mut list = v_flex().w_full().py_1().rounded(theme.radius_lg).border_1().border_color(theme.border).bg(theme.popover).shadow_md();
    for (position, (name, description)) in commands.iter().enumerate() {
        let text = format!("/{name} ");
        list = list.child(
            h_flex()
                .id(SharedString::from(format!("slash-command-{name}")))
                .h(theme::sizes::ROW_HEIGHT)
                .px_2()
                .gap_2()
                .items_center()
                .cursor_pointer()
                .when(position == highlight, |row| row.bg(theme.list_active))
                .hover(|style| style.bg(theme.list_hover))
                .child(div().flex_none().text_sm().font_family(theme.mono_font_family.clone()).child(format!("/{name}")))
                .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(description.clone()))
                .on_click(cx.listener(move |this, _, window, cx| choose(this, text.clone(), window, cx))),
        );
    }
    list
}

pub(crate) fn render_permission<V: 'static>(request: &PermissionRequest, answer: AnswerPermission<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
    let theme = cx.theme().clone();
    let request_id = request.request_id;
    let mut buttons = h_flex().gap_1().flex_wrap();
    for option in &request.options {
        let label = option.name.clone().unwrap_or_else(|| option.option_id.clone());
        let option_id = option.option_id.clone();
        let rejects = option.kind.as_deref().is_some_and(|kind| kind.starts_with("reject"));
        let button = Button::new(SharedString::from(format!("permission-{}", option.option_id))).label(label);
        let button = if rejects { button.outline() } else { button.primary() };
        buttons = buttons.child(button.on_click(cx.listener(move |this, _, _, _| answer(this, request_id, Some(option_id.clone())))));
    }
    buttons = buttons.child(Button::new("permission-cancel").ghost().label("Cancel").on_click(cx.listener(move |this, _, _, _| answer(this, request_id, None))));
    v_flex()
        .p_2()
        .gap_2()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.warning)
        .bg(theme.warning.opacity(0.08))
        .child(h_flex().gap_1p5().items_center().text_sm().child(ui::mirai_icon("warning").small().text_color(theme.warning)).child(div().min_w_0().child(request.title.clone())))
        .when_some(request.description.clone(), |card, description| card.child(div().text_xs().text_color(theme.muted_foreground).child(description)))
        .child(buttons)
}

pub(crate) fn send_permission_answer(hub: &HubHandle, thread_id: Option<String>, request_id: u64, option_id: Option<String>) {
    if let Some(thread_id) = thread_id {
        hub.send(HubCall::PermissionAnswer { thread_id, request_id, option_id });
    }
}

pub(crate) fn render_mode_pill(id: &'static str, hub: HubHandle, thread_id: String, modes: Vec<SessionMode>, current: Option<String>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let label = modes.iter().find(|mode| Some(&mode.id) == current.as_ref()).map(|mode| mode.name.clone()).unwrap_or_else(|| "Mode".to_string());
    let content = crate::composer_kit::mode_chip_content(label, &theme);
    crate::composer_kit::pill(id, false, &theme).child(content).tooltip("Permission mode").dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, _, _| {
        menu = menu.label("Modes");
        for mode in &modes {
            let (hub, thread_id, mode_id) = (hub.clone(), thread_id.clone(), mode.id.clone());
            let item = crate::chat_pickers::described_item(mode.name.clone(), Some(mode.description.clone()));
            menu = menu.item(item.checked(Some(&mode.id) == current.as_ref()).on_click(move |_, _, _| hub.send(HubCall::ThreadSetMode { thread_id: thread_id.clone(), mode_id: mode_id.clone() })));
        }
        ui::picker_menu(menu)
    })
}
