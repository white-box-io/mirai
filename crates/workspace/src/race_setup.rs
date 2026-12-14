//! "Race on 2-3 agents": the same task on several accounts, each in its own git worktree.
//! This file holds the entry points (project check, account picker drawer). The running race is in `race_view.rs`.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::*;
use hub::HubHandle;
use std::collections::HashMap;
use std::path::Path;

use crate::drawer::Drawer;
use crate::race_store;
use crate::race_view::{RaceFooter, RaceView};
use crate::todo_agent::{agent_options, model_options};
use crate::{MiraiWindow, NoticeExt as _};

pub(crate) const MIN_ACCOUNTS: usize = 2;
pub(crate) const MAX_ACCOUNTS: usize = 3;

/// Why a race cannot start in this project, or None.
pub(crate) fn blocker_text(project: &str) -> Option<&'static str> {
    let path = Path::new(project);
    git_panel::race_git::race_blocker(git_panel::race_git::has_git_folder(path), crate::editor_header::is_linked_to_server(path))
}

pub(crate) fn can_start(picked: usize) -> bool {
    (MIN_ACCOUNTS..=MAX_ACCOUNTS).contains(&picked)
}

/// `picked` with `id` added or removed; adding past the limit changes nothing.
pub(crate) fn toggled(picked: &[String], id: &str) -> Vec<String> {
    let mut next: Vec<String> = picked.to_vec();
    if let Some(position) = next.iter().position(|picked_id| picked_id == id) {
        next.remove(position);
    } else if next.len() < MAX_ACCOUNTS {
        next.push(id.to_string());
    }
    next
}

struct RaceSetup {
    mirai: WeakEntity<MiraiWindow>,
    hub: HubHandle,
    project: String,
    prompt: String,
    todo_id: Option<u64>,
    options: Vec<(String, String)>,
    picked: Vec<String>,
    /// Model picked per account id; missing = the account's default.
    models: HashMap<String, String>,
}

impl RaceSetup {
    fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        self.picked = toggled(&self.picked, id);
        cx.notify();
    }

    fn set_model(&mut self, id: &str, model: String, cx: &mut Context<Self>) {
        self.models.insert(id.to_string(), model);
        cx.notify();
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !can_start(self.picked.len()) {
            return;
        }
        let accounts: Vec<(String, String, String)> = self
            .options
            .iter()
            .filter(|(id, _)| self.picked.contains(id))
            .map(|(id, name)| (id.clone(), name.clone(), self.models.get(id).cloned().unwrap_or_default()))
            .collect();
        let (project, prompt, todo_id) = (self.project.clone(), self.prompt.clone(), self.todo_id);
        let _ = self.mirai.update(cx, |mirai, cx| mirai.start_race(project, prompt, todo_id, accounts, window, cx));
    }

    fn render_model_button(&self, index: usize, id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let models = model_options(&self.hub, id);
        let chosen = self.models.get(id).cloned().unwrap_or_default();
        let label = models.iter().find(|(model_id, _)| *model_id == chosen).map(|(_, name)| name.clone()).unwrap_or_else(|| "Account default".to_string());
        let (view, account) = (cx.entity(), id.to_string());
        Button::new(SharedString::from(format!("race-model-{index}"))).outline().label(label).dropdown_menu(move |menu, _, _| {
            let pick = |label: String, checked: bool, model: String| {
                let (view, account) = (view.clone(), account.clone());
                PopupMenuItem::new(label).checked(checked).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_model(&account, model.clone(), cx)))
            };
            let mut menu = ui::picker_menu(menu).item(pick("Account default".into(), chosen.is_empty(), String::new()));
            for (model_id, name) in &models {
                menu = menu.item(pick(name.clone(), *model_id == chosen, model_id.clone()));
            }
            menu
        })
    }
}

impl Render for RaceSetup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let rows: Vec<AnyElement> = self
            .options
            .iter()
            .enumerate()
            .map(|(index, (id, name))| {
                let is_picked = self.picked.contains(id);
                let model_button = is_picked.then(|| self.render_model_button(index, id, cx));
                let toggle_id = id.clone();
                h_flex()
                    .h(px(34.))
                    .w_full()
                    .px_3()
                    .gap_2()
                    .items_center()
                    .child(
                        h_flex()
                            .id(("race-account", index))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap_2()
                            .items_center()
                            .cursor_pointer()
                            .child(Checkbox::new(("race-account-check", index)).checked(is_picked))
                            .child(div().flex_1().min_w_0().truncate().text_sm().child(name.clone()))
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle(&toggle_id, cx))),
                    )
                    .children(model_button)
                    .into_any_element()
            })
            .collect();
        let hint = format!("Pick {MIN_ACCOUNTS} or {MAX_ACCOUNTS} accounts. Each works in its own copy of the project; nothing touches your files until you choose one.");
        v_flex()
            .size_full()
            .child(v_flex().flex_none().p_3().gap_1().child(div().text_xs().text_color(theme.muted_foreground).child(hint)).child(div().text_sm().line_clamp(3).child(self.prompt.clone())))
            .child(v_flex().id("race-accounts").flex_1().min_h_0().border_t_1().border_color(theme.border).overflow_y_scrollbar().children(rows))
    }
}

struct RaceSetupFooter {
    view: Entity<RaceSetup>,
    _view_subscription: Subscription,
}

impl Render for RaceSetupFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picked = self.view.read(cx).picked.len();
        let view = self.view.clone();
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .justify_end()
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(cx.theme().muted_foreground).child(format!("{picked} of {MAX_ACCOUNTS} picked")))
            .child(Button::new("race-start").label("Start race").primary().disabled(!can_start(picked)).on_click(move |_, window, cx| view.update(cx, |view, cx| view.start(window, cx))))
    }
}

impl MiraiWindow {
    /// Opens the account picker for a race on `prompt` in `project`; says why when a race is not possible.
    pub(crate) fn open_race_setup(&mut self, project: String, prompt: String, todo_id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(reason) = blocker_text(&project) {
            self.hub.read_notice(reason.to_string());
            cx.notify();
            return;
        }
        if prompt.trim().is_empty() {
            self.hub.read_notice("Write the task first, then start a race".to_string());
            cx.notify();
            return;
        }
        let options = agent_options(&self.hub);
        let (mirai, hub) = (cx.entity().downgrade(), self.hub.clone());
        let view = cx.new(|_| RaceSetup { mirai, hub, project, prompt, todo_id, options, picked: Vec::new(), models: HashMap::new() });
        let footer = cx.new(|cx| RaceSetupFooter { view: view.clone(), _view_subscription: cx.observe(&view, |_, _, cx| cx.notify()) });
        let drawer = Drawer::new("Race on 2-3 agents".into(), "Same task, separate copies".into(), view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }

    pub(crate) fn start_race(&mut self, project: String, prompt: String, todo_id: Option<u64>, accounts: Vec<(String, String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_drawer(cx);
        let (hub, mirai) = (self.hub.clone(), cx.entity().downgrade());
        let race = cx.new(|cx| RaceView::new(hub, mirai, project, prompt, todo_id, accounts, cx));
        self.races.push(race.clone());
        self.sync_race_todos(cx);
        self.open_race_results(race, window, cx);
    }

    /// App start: bring back every race that was open when Mirai closed. The first one's results drawer opens;
    /// the others are in the composer "+" menu and on their todo.
    pub(crate) fn restore_saved_races(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut restored: Vec<Entity<RaceView>> = Vec::new();
        for saved in race_store::load() {
            let has_worktree = saved.candidates.iter().any(|candidate| Path::new(&candidate.folder).is_dir());
            if !Path::new(&saved.project).is_dir() || !has_worktree {
                race_store::remove(&saved.id);
                continue;
            }
            let (hub, mirai) = (self.hub.clone(), cx.entity().downgrade());
            restored.push(cx.new(|cx| RaceView::restore(hub, mirai, saved, cx)));
        }
        self.races.extend(restored.iter().cloned());
        self.sync_race_todos(cx);
        if let Some(first) = restored.into_iter().next() {
            self.open_race_results(first, window, cx);
        }
    }

    /// The todo page shows a "Race results" button for todos that have an open race.
    fn sync_race_todos(&mut self, cx: &mut Context<Self>) {
        let todo_ids: Vec<u64> = self.races.iter().filter_map(|race| race.read(cx).todo_id()).collect();
        self.todo.update(cx, |todo, cx| todo.set_race_todos(todo_ids, cx));
    }

    /// Opens the results of the race for this todo.
    pub(crate) fn open_race_for_todo(&mut self, todo_id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let race = self.races.iter().find(|race| race.read(cx).todo_id() == Some(todo_id)).cloned();
        if let Some(race) = race {
            self.open_race_results(race, window, cx);
        }
    }

    pub(crate) fn open_race_results(&mut self, race: Entity<RaceView>, window: &mut Window, cx: &mut Context<Self>) {
        let subtitle = race.read(cx).subtitle();
        let footer = cx.new(|cx| RaceFooter::new(race.clone(), cx));
        let drawer = Drawer::new("Race results".into(), subtitle, race.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }

    /// The race is over (a candidate was used, or all were discarded): close its drawers and say what happened.
    /// `winner` is the todo and thread of the candidate that was used; the todo then points at that thread.
    pub(crate) fn finish_race(&mut self, race_id: &str, message: String, winner: Option<(u64, String)>, cx: &mut Context<Self>) {
        if let Some((todo_id, thread_id)) = winner {
            self.todo.update(cx, |todo, cx| todo.attach_thread(todo_id, thread_id, cx));
        }
        self.races.retain(|race| race.read(cx).race_id() != race_id);
        self.sync_race_todos(cx);
        self.drawer = None;
        self.drawer_stack.clear();
        self.hub.read_notice(message);
        self.git_panel.update(cx, |panel, cx| panel.refresh(cx));
        cx.notify();
    }

    /// App start: remove race worktrees older than a week that an earlier run left behind.
    pub(crate) fn clean_old_race_worktrees(&self, cx: &mut Context<Self>) {
        let mut folders: Vec<String> = {
            let hub = self.hub.read();
            agent::projects::known_projects(&hub.projects, &hub.local_project_settings()).into_iter().map(|(folder, _, _)| folder).collect()
        };
        folders.push(self.project_root.clone());
        let open_races: Vec<String> = race_store::load().into_iter().map(|race| race.id).collect();
        cx.background_executor()
            .spawn(async move {
                for folder in folders {
                    git_panel::race_git::cleanup_orphans(Path::new(&folder), git_panel::race_git::ORPHAN_AGE, &open_races);
                }
            })
            .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{blocker_text, can_start, toggled};

    #[test]
    fn two_or_three_accounts_start_a_race() {
        assert!(!can_start(0) && !can_start(1));
        assert!(can_start(2) && can_start(3));
        assert!(!can_start(4));
    }

    #[test]
    fn picking_stops_at_three_and_a_second_click_unpicks() {
        let mut picked: Vec<String> = Vec::new();
        for id in ["a", "b", "c", "d"] {
            picked = toggled(&picked, id);
        }
        assert_eq!(picked, ["a", "b", "c"]);
        assert_eq!(toggled(&picked, "b"), ["a", "c"]);
    }

    #[test]
    fn a_folder_without_git_says_why() {
        let reason = blocker_text("C:/definitely/not/a/project").unwrap();
        assert!(reason.contains("git"));
    }
}
