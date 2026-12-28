//! The access pill in the main window's message box: the same four levels as work mode, Plan first, and the
//! commands always allowed in the thread's project. Work mode's version: `mmwm/src/composer/access_menu.rs`.

use agent::access::AccessLevel;
use agent::thread::PLAN_FIRST_MODE_ID;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::*;
use hub::{HubCall, HubHandle};

use crate::MiraiWindow;
use crate::chat_pickers::described_item;
use crate::composer_kit;
use crate::thread_view::ThreadSnapshot;

const LEVELS: [AccessLevel; 4] = [AccessLevel::ReadOnly, AccessLevel::Ask, AccessLevel::Edit, AccessLevel::Full];

/// The agent mode Plan first hands back to: the one it had before, else "default", else the first other one.
pub(crate) fn mode_after_plan_first(modes: &[String], before: Option<&str>) -> Option<String> {
    let others = || modes.iter().filter(|mode| mode.as_str() != PLAN_FIRST_MODE_ID);
    let before = before.filter(|before| others().any(|mode| mode == before)).map(String::from);
    before.or_else(|| others().find(|mode| mode.as_str() == "default").cloned()).or_else(|| others().next().cloned())
}

/// What the pill needs, copied so the menu can be built after the frame.
#[derive(Clone)]
struct AccessPill {
    thread_id: Option<String>,
    folder: String,
    level: AccessLevel,
    plan_first: Option<bool>,
}

impl AccessPill {
    fn of(thread: Option<&ThreadSnapshot>) -> Self {
        match thread {
            Some(thread) => Self {
                thread_id: Some(thread.id.clone()),
                folder: thread.cwd.clone(),
                level: thread.access,
                plan_first: thread.modes.iter().any(|mode| mode.id == PLAN_FIRST_MODE_ID).then(|| thread.current_mode.as_deref() == Some(PLAN_FIRST_MODE_ID)),
            },
            None => Self { thread_id: None, folder: String::new(), level: agent::store::load_preferences().default_access, plan_first: None },
        }
    }

    fn label(&self) -> String {
        match self.plan_first {
            Some(true) => format!("{} · plan first", self.level.label()),
            _ => self.level.label().to_string(),
        }
    }
}

impl MiraiWindow {
    pub(crate) fn render_access_pill(&self, thread: Option<&ThreadSnapshot>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let pill = AccessPill::of(thread);
        let content = composer_kit::mode_chip_content(pill.label(), self.composer_row_width.is_compact(), &theme);
        let (hub, view) = (self.hub.clone(), cx.entity());
        composer_kit::pill("thread-access", false, &theme).child(content).tooltip("What the agent may do without asking").dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
            agent::sounds::play(agent::sounds::Sound::MenuOpen);
            let menu = level_items(menu.label("Access for every agent"), &pill, &hub);
            let menu = plan_first_item(menu, &pill, &hub);
            ui::picker_menu(allowed_items(menu, &pill, &hub, &view))
        })
    }

    fn open_allow_command_dialog(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("cargo test"));
        let hub = self.hub.clone();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, cx| {
            let (input_for_ok, hub, thread_id) = (input.clone(), hub.clone(), thread_id.clone());
            let note = div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("No agent asks for it again in this project. A command that starts with it counts too.");
            dialog.title("Always allow a command").child(Input::new(&input)).child(note).footer(crate::dialogs::footer("Allow")).on_ok(move |_, _, cx| {
                let command = input_for_ok.read(cx).value().trim().to_string();
                if command.is_empty() {
                    return false;
                }
                agent::sounds::play(agent::sounds::Sound::Confirm);
                hub.send(HubCall::AllowCommand { thread_id: thread_id.clone(), command });
                true
            })
        });
    }
}

fn level_items(mut menu: PopupMenu, pill: &AccessPill, hub: &HubHandle) -> PopupMenu {
    for level in LEVELS {
        let (hub, thread_id) = (hub.clone(), pill.thread_id.clone());
        let item = described_item(level.label().to_string(), Some(level.note().to_string()));
        menu = menu.item(item.checked(level == pill.level).on_click(move |_, _, _| pick_level(&hub, thread_id.clone(), level)));
    }
    menu
}

/// On a thread the hub also keeps the level for the next new thread; without one only that is saved.
fn pick_level(hub: &HubHandle, thread_id: Option<String>, level: AccessLevel) {
    agent::sounds::play(agent::sounds::Sound::Toggle);
    match thread_id {
        Some(thread_id) => hub.send(HubCall::ThreadSetAccess { thread_id, level }),
        None => {
            let mut preferences = agent::store::load_preferences();
            preferences.default_access = level;
            agent::store::save_preferences(&preferences);
        }
    }
}

fn plan_first_item(menu: PopupMenu, pill: &AccessPill, hub: &HubHandle) -> PopupMenu {
    let (Some(on), Some(thread_id)) = (pill.plan_first, pill.thread_id.clone()) else { return menu };
    let hub = hub.clone();
    let item = described_item("Plan first".into(), Some("Research read-only, propose a roadmap, run it after you approve".into()));
    menu.separator().item(item.checked(on).on_click(move |_, _, _| toggle_plan_first(&hub, &thread_id, on)))
}

fn toggle_plan_first(hub: &HubHandle, thread_id: &str, on: bool) {
    agent::sounds::play(agent::sounds::Sound::Toggle);
    let mode_id = match on {
        false => Some(PLAN_FIRST_MODE_ID.to_string()),
        true => {
            let hub = hub.read();
            let thread = hub.thread(thread_id);
            let modes: Vec<String> = thread.map(|thread| thread.modes.iter().map(|mode| mode.id.clone()).collect()).unwrap_or_default();
            let before = thread.and_then(|thread| thread.plan_mode.as_ref()).and_then(|plan| plan.restore_mode.clone());
            mode_after_plan_first(&modes, before.as_deref())
        }
    };
    if let Some(mode_id) = mode_id {
        hub.send(HubCall::ThreadSetMode { thread_id: thread_id.to_string(), mode_id });
    }
}

/// The project's always allowed commands; picking one makes agents ask for it again. Read once per opening.
fn allowed_items(menu: PopupMenu, pill: &AccessPill, hub: &HubHandle, view: &Entity<MiraiWindow>) -> PopupMenu {
    let Some(thread_id) = pill.thread_id.clone() else { return menu };
    let allowed = office::connection::link_holding(&pill.folder).map(|link| link.allowed_commands).unwrap_or_default();
    let mut menu = menu.separator().label(format!("Always allowed in {}", crate::short_folder_name(&pill.folder)));
    for command in allowed {
        let (hub, thread_id) = (hub.clone(), thread_id.clone());
        let item = described_item(command.clone(), Some("Click to ask for it again".into()));
        menu = menu.item(item.on_click(move |_, _, _| {
            agent::sounds::play(agent::sounds::Sound::Removed);
            hub.send(HubCall::ForgetCommand { thread_id: thread_id.clone(), command: command.clone() });
        }));
    }
    let view = view.clone();
    menu.item(PopupMenuItem::new("Add a command…").on_click(move |_, window, cx| view.update(cx, |this, cx| this.open_allow_command_dialog(thread_id.clone(), window, cx))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn plan_first_hands_back_the_mode_it_had() {
        let modes: Vec<String> = ["default", "acceptEdits", PLAN_FIRST_MODE_ID].map(String::from).to_vec();
        assert_eq!(mode_after_plan_first(&modes, Some("acceptEdits")).as_deref(), Some("acceptEdits"));
        assert_eq!(mode_after_plan_first(&modes, Some("gone")).as_deref(), Some("default"));
        assert_eq!(mode_after_plan_first(&modes[1..], None).as_deref(), Some("acceptEdits"));
        assert_eq!(mode_after_plan_first(&modes[2..], None), None);
    }
}
